// Pure functions that turn a card + template into what gets drawn: which
// template version applies, colors, visibility, text with placeholders and
// keywords. No React, no DOM: the designer, the library, the card editor and
// (later) the game table all draw cards through these.
import { iconMarkup, parseMarkup, type StyledRun } from "./markup";
import {
  MAX_PAINT_COLORS,
  type Card,
  type CardSetData,
  type CardTypeData,
  type Component,
  type FieldDef,
  type Paint,
  type RarityData,
  type SetupItem,
  type SetupSnapshot,
  type ShowRule,
  type TemplateData,
} from "../api/types";
import { ANY_ELEMENT, DEFAULT_TAG_SEPARATOR, isX } from "../api/types";
import { formatFieldValue } from "../setup/format";
import { cardTagColor } from "../setup/tags";

/** Everything a card drawing needs besides the card and the template. */
export interface RenderContext {
  snap: SetupSnapshot;
  /** URL for an asset id (cfasset URL on screen, data URL when exporting). */
  assetHref: (id: string) => string;
  /** A stand-in for the artwork a card does not have (hub/Styled.tsx); missing: the window stays empty. */
  painting?: (card: CardLike) => { url: string; x: number; y: number; zoom: number; flip: boolean };
}

/** The card's values as seen by a template. */
export interface CardLike {
  name: string;
  cardTypeId: string;
  values: Record<string, unknown>;
  layout?: Card["layout"];
}

export function cardType(snap: SetupSnapshot, id: string): SetupItem<CardTypeData> | undefined {
  return snap.cardTypes.find((t) => t.id === id);
}

/** The template a card is drawn with: its own choice, else its type's default. */
export function effectiveTemplateId(card: Pick<Card, "cardTypeId" | "templateId">, snap: SetupSnapshot): string | null {
  return card.templateId ?? cardType(snap, card.cardTypeId)?.data.templateId ?? null;
}

/** The published template document a card is drawn with, or null. */
export function templateForCard(
  card: Pick<Card, "cardTypeId" | "templateId" | "templateVersion">,
  snap: SetupSnapshot,
): { templateId: string; version: number; data: TemplateData } | null {
  const id = effectiveTemplateId(card, snap);
  if (!id) return null;
  const latest = snap.templateInfo.find((i) => i.id === id)?.latestVersion ?? 0;
  const want = card.templateVersion ?? latest;
  const v =
    snap.templateVersions.find((x) => x.templateId === id && x.version === want) ??
    snap.templateVersions.find((x) => x.templateId === id && x.version === latest);
  if (v) return { templateId: id, version: v.version, data: v.data };
  // Not published (should not happen): fall back to the working copy.
  const t = snap.templates.find((x) => x.id === id);
  return t ? { templateId: id, version: 0, data: t.data } : null;
}

const asList = (v: unknown): string[] => (Array.isArray(v) ? v.filter((x): x is string => typeof x === "string") : typeof v === "string" && v ? [v] : []);

function field(ty: CardTypeData | undefined, id: string | null | undefined): FieldDef | undefined {
  return id ? ty?.fields.find((f) => f.id === id) : undefined;
}

/** Element ids of a card, in order: from `fieldId`, or its first element field. */
export function elementIds(card: CardLike, snap: SetupSnapshot, fieldId?: string | null): string[] {
  const ty = cardType(snap, card.cardTypeId)?.data;
  const f = fieldId ? field(ty, fieldId) : ty?.fields.find((x) => x.kind === "element");
  if (!f) return [];
  if (f.kind === "elementCost") return Object.keys((card.values[f.id] as Record<string, number>) ?? {}).filter((k) => k !== ANY_ELEMENT);
  return asList(card.values[f.id]);
}

/** The set a card belongs to: from `fieldId`, or its first set field. */
export function cardSetOf(card: CardLike, snap: SetupSnapshot, fieldId?: string | null): SetupItem<CardSetData> | undefined {
  const ty = cardType(snap, card.cardTypeId)?.data;
  const f = fieldId ? field(ty, fieldId) : ty?.fields.find((x) => x.kind === "cardSet");
  if (!f || f.kind !== "cardSet") return undefined;
  const id = asList(card.values[f.id])[0];
  return (snap.cardSets ?? []).find((s) => s.id === id);
}

/** What a set shows when it has no symbol: its code, or its name's first letters. */
export function setCode(set: { name: string; data: CardSetData }): string {
  return (set.data.code?.trim() || set.name.replace(/[^\p{L}\p{N}]/gu, "").slice(0, 3)).toUpperCase();
}

/** The card's rarity (from its type's rarity field), if it has one. */
export function rarityOf(card: CardLike, snap: SetupSnapshot): SetupItem<RarityData> | undefined {
  const f = cardType(snap, card.cardTypeId)?.data.fields.find((x) => x.kind === "rarity");
  const id = f ? card.values[f.id] : undefined;
  return typeof id === "string" ? snap.rarities.find((r) => r.id === id) : undefined;
}

/** The icon a shape draws instead of its outline: the card's rarity icon, when the shape asks for it. */
export function rarityIconAsset(c: Component, card: CardLike, snap: SetupSnapshot): string | null {
  return c.kind === "shape" && c.rarityIcon ? (rarityOf(card, snap)?.data.iconAssetId ?? null) : null;
}

/** The color a paint resolves to for a card (null = nothing drawn). */
export function resolvePaint(p: Paint | null | undefined, card: CardLike, snap: SetupSnapshot): string | null {
  if (!p) return null;
  switch (p.type) {
    case "fixed":
      return p.color;
    case "element": {
      const first = elementIds(card, snap, p.field)[0];
      return snap.elements.find((e) => e.id === first)?.data.color ?? p.fallback;
    }
    case "rarity":
      return rarityOf(card, snap)?.data.color ?? p.fallback;
    case "cardType":
      return cardType(snap, card.cardTypeId)?.data.color ?? p.fallback;
    case "elements":
      return paintColors(p, card, snap)[0];
    case "tags":
      return cardTagColor(card, snap) ?? p.fallback;
  }
}

/** Every color a paint stands for: one, or each of the card's elements (up to 5) for "elements". */
export function paintColors(p: Paint | null | undefined, card: CardLike, snap: SetupSnapshot): string[] {
  if (!p) return [];
  if (p.type !== "elements") {
    const c = resolvePaint(p, card, snap);
    return c ? [c] : [];
  }
  const colors = elementIds(card, snap, p.field)
    .map((id) => snap.elements.find((e) => e.id === id)?.data.color)
    .filter((c): c is string => !!c)
    .slice(0, MAX_PAINT_COLORS);
  return colors.length ? colors : [p.fallback];
}

const isEmpty = (v: unknown) =>
  v === undefined || v === null || v === "" || (Array.isArray(v) && v.length === 0) || (typeof v === "object" && !Array.isArray(v) && Object.keys(v as object).length === 0);

/**
 * Who made a card's pictures: the artists written down for the pictures in
 * its image fields, in field order.
 */
export function cardArtist(card: CardLike, snap: SetupSnapshot): string {
  const artists = snap.artists;
  if (!artists) return "";
  const names = (cardType(snap, card.cardTypeId)?.data.fields ?? [])
    .filter((f) => f.kind === "image")
    .map((f) => artists[String(card.values[f.id] ?? "")])
    .filter(Boolean);
  return [...new Set(names)].join(" / ");
}

/** "artist" names the picture's artist unless the card type has a field of its own with that key. */
export const isArtistKey = (key: string, card: CardLike, snap: SetupSnapshot) => key === "artist" && !field(cardType(snap, card.cardTypeId)?.data, key);

/** Raw value of a field, or the card name for "name". */
function rawValue(card: CardLike, key: string, snap: SetupSnapshot): unknown {
  if (key === "name") return card.name;
  return isArtistKey(key, card, snap) ? cardArtist(card, snap) : card.values[key];
}

/** Display text of a field ("name", "type" and "artist" are built in). Tags are joined with `tagSeparator` when given. */
export function fieldText(card: CardLike, key: string, snap: SetupSnapshot, tagSeparator?: string): string {
  if (key === "name") return card.name;
  const ty = cardType(snap, card.cardTypeId);
  if (key === "type") return ty?.name ?? "";
  const f = field(ty?.data, key);
  if (!f) return key === "artist" ? cardArtist(card, snap) : "";
  const v = card.values[key];
  if (f.kind === "element") return asList(v).map((id) => snap.elements.find((e) => e.id === id)?.name ?? "").filter(Boolean).join(" / ");
  if (f.kind === "tags" && tagSeparator != null) return asList(v).filter(Boolean).join(tagSeparator);
  if (f.kind === "number" && isX(v)) return X_GLYPH;
  return formatFieldValue(f, v, snap);
}

function numeric(v: unknown): number | null {
  if (typeof v === "number") return v;
  if (v && typeof v === "object" && !Array.isArray(v)) return Object.values(v as Record<string, number>).reduce((a, b) => a + (Number(b) || 0), 0);
  return null;
}

/** Whether a show rule holds for a card. */
export function ruleHolds(rule: ShowRule, card: CardLike, snap: SetupSnapshot): boolean {
  const v = rawValue(card, rule.field, snap);
  const want = rule.value;
  switch (rule.op) {
    case "isEmpty":
      return isEmpty(v);
    case "notEmpty":
      return !isEmpty(v);
    case "atLeast":
      return numeric(v) !== null && numeric(v)! >= Number(want);
    case "atMost":
      return numeric(v) !== null && numeric(v)! <= Number(want);
    case "contains":
      return fieldText(card, rule.field, snap).toLowerCase().includes(String(want ?? "").toLowerCase());
    case "equals": {
      if (typeof want === "string") {
        const w = want.toLowerCase();
        return asList(v).includes(want) || fieldText(card, rule.field, snap).toLowerCase() === w || fieldText(card, rule.field, snap).toLowerCase().split(" / ").includes(w);
      }
      return v === want || numeric(v) === want;
    }
  }
}

/** Whether a component is drawn for a card (hidden flag, per-card hide, show rules). */
export function isVisible(c: Component, card: CardLike, snap: SetupSnapshot): boolean {
  const o = card.layout?.[c.id];
  if (o?.hidden != null) return !o.hidden;
  if (c.hidden) return false;
  return c.showWhen.every((r) => ruleHolds(r, card, snap));
}

/**
 * Text of a text component: the bound field's value (through `{value}`), or
 * the static text with `{field}` placeholders. Tags are joined with the
 * template's separator.
 */
export function componentText(c: Component, card: CardLike, snap: SetupSnapshot, tagSeparator: string = DEFAULT_TAG_SEPARATOR): string {
  const override = card.layout?.[c.id]?.text;
  if (override != null) return override;
  const value = c.field ? fieldText(card, c.field, snap, tagSeparator) : "";
  const pattern = c.text || (c.field ? "{value}" : "");
  if (c.field && value === "" && /^\s*[^{}]*\{value\}[^{}]*\s*$/.test(pattern)) return "";
  const token = (all: string, key: string): string => {
    if (key === "value") return value;
    if (key === "name" || key === "type" || key === "element") {
      if (key === "element") return elementIds(card, snap).map((id) => snap.elements.find((e) => e.id === id)?.name ?? "").filter(Boolean).join(" / ");
      return fieldText(card, key, snap);
    }
    return key === "artist" || cardType(snap, card.cardTypeId)?.data.fields.some((f) => f.id === key) ? fieldText(card, key, snap, tagSeparator) : all;
  };
  const TOKEN = /\{([a-z][a-z0-9_]*)\}/g;
  // "[ - {subtypes}]" is shown only when every placeholder inside has a value.
  const optional = pattern.replace(/\[([^[\]]*\{[a-z][a-z0-9_]*\}[^[\]]*)\]/g, (_all, inner: string) => {
    let empty = false;
    const out = inner.replace(TOKEN, (all, key: string) => {
      const v = token(all, key);
      if (v === "" || v === all) empty = true;
      return v;
    });
    return empty ? "" : out;
  });
  return optional.replace(TOKEN, token);
}

/** A run of text drawn in one style. */
export type Segment = StyledRun;

/**
 * The keyword a `{…}` token names (without braces), and the values after its
 * name ("2" in "Rally 2"). The longest name wins; case is ignored (same as
 * the engine).
 */
function matchKeyword(token: string, snap: SetupSnapshot) {
  const t = token.trim().toLowerCase();
  let best: SetupSnapshot["keywords"][number] | undefined;
  for (const k of snap.keywords) {
    const n = k.name.trim().toLowerCase();
    if (n && (t === n || t.startsWith(`${n} `)) && n.length > (best?.name.trim().length ?? 0)) best = k;
  }
  return best && { keyword: best, rest: token.trim().slice(best.name.trim().length).trim() };
}

/**
 * Split card text into styled runs: formatting markup (see markup.ts) and
 * keywords. `{Name}` that matches a keyword (case-insensitive) becomes the
 * keyword's name in bold, with its values (`{Rally 2}`); other braces stay
 * as typed.
 */
export function keywordSegments(text: string, snap: SetupSnapshot): Segment[] {
  const out: Segment[] = [];
  const re = /\{([^{}\n]{1,60})\}/g;
  for (const run of parseMarkup(text)) {
    if (run.icon) {
      // An icon that names nothing is shown as typed, so the mistake is visible.
      const { icon, text: _t, ...style } = run;
      if (inlineIcon(icon, snap)) out.push(run);
      else out.push({ ...style, text: iconMarkup(icon) });
      continue;
    }
    const { text: t, ...style } = run;
    let last = 0;
    for (const m of t.matchAll(re)) {
      const kw = matchKeyword(m[1], snap);
      if (!kw) continue;
      if (m.index! > last) out.push({ ...style, text: t.slice(last, m.index) });
      out.push({ ...style, text: kw.rest ? `${kw.keyword.name} ${kw.rest}` : kw.keyword.name, bold: true });
      last = m.index! + m[0].length;
    }
    if (last < t.length) out.push({ ...style, text: t.slice(last) });
  }
  return out.length ? out : [{ text: "" }];
}

/** The circled X drawn for a dynamic value. */
export const X_ICON: InlineIcon = { assetId: null, color: "#c9c3b6", label: "X" };
/** How a value of X reads in card text: a circled X. */
export const X_GLYPH = "\u24CD";

/** What an inline [icon=…] draws: a picture, or (an element or resource without one) a colored dot with its first letter. */
export interface InlineIcon {
  assetId: string | null;
  color: string;
  label: string;
}

/**
 * What an inline icon names: an imported icon by file name or asset id, else
 * an element or resource by name (all case-insensitive). Null when nothing matches.
 */
export function inlineIcon(value: string, snap: SetupSnapshot): InlineIcon | null {
  const v = value.trim().toLowerCase();
  const icons = snap.icons ?? [];
  const file = icons.find((i) => i.id.toLowerCase() === v) ?? icons.find((i) => i.fileName.toLowerCase() === v);
  if (file) return { assetId: file.id, color: "#9a968e", label: file.fileName };
  // [icon=X] is the built-in dynamic value symbol: an X in a circle.
  if (v === "x" && !snap.elements.some((e) => e.name.toLowerCase() === v) && !snap.resources.some((r) => r.name.toLowerCase() === v)) return X_ICON;
  const named = snap.elements.find((e) => e.name.toLowerCase() === v) ?? snap.resources.find((r) => r.name.toLowerCase() === v);
  if (named) return { assetId: named.data.iconAssetId, color: named.data.color, label: named.name };
  return null;
}

/** Icons written in a text that name no icon, element or resource, as typed. */
export function unknownIcons(text: string, snap: SetupSnapshot): string[] {
  const out: string[] = [];
  for (const r of parseMarkup(text)) {
    if (r.icon && !inlineIcon(r.icon, snap)) {
      const m = iconMarkup(r.icon);
      if (!out.includes(m)) out.push(m);
    }
  }
  return out;
}

/** Keyword ids written as `{Name}` or `{Name values}` in a text, and the braced words that match no keyword. */
export function scanKeywords(text: string, snap: SetupSnapshot): { found: string[]; unknown: string[] } {
  const found: string[] = [];
  const unknown: string[] = [];
  for (const m of text.matchAll(/\{([^{}\n]{1,60})\}/g)) {
    const token = m[1].trim();
    const kw = matchKeyword(token, snap)?.keyword;
    if (kw) {
      if (!found.includes(kw.id)) found.push(kw.id);
    } else if (token && !unknown.includes(token)) unknown.push(token);
  }
  return { found, unknown };
}

/** One entry of a cost component. */
export interface CostEntry {
  key: string;
  /** A number, or "X". */
  amount: number | string;
  color: string;
  iconAssetId: string | null;
  label: string;
}

/** Entries of a cost or element cost field, in setup order ("any" first). */
export function costEntries(card: CardLike, fieldId: string | null, snap: SetupSnapshot): CostEntry[] {
  const ty = cardType(snap, card.cardTypeId)?.data;
  const f = fieldId ? field(ty, fieldId) : ty?.fields.find((x) => x.kind === "elementCost" || x.kind === "cost");
  if (!f || (f.kind !== "cost" && f.kind !== "elementCost")) return [];
  const v = (card.values[f.id] as Record<string, number | string> | undefined) ?? {};
  const out: CostEntry[] = [];
  if (f.kind === "elementCost") {
    if (v[ANY_ELEMENT]) out.push({ key: ANY_ELEMENT, amount: v[ANY_ELEMENT], color: "#9a968e", iconAssetId: null, label: "Any" });
    for (const e of snap.elements) {
      if (v[e.id]) out.push({ key: e.id, amount: v[e.id], color: e.data.color, iconAssetId: e.data.iconAssetId, label: e.name });
    }
  } else {
    for (const r of snap.resources) {
      if (v[r.id] !== undefined) out.push({ key: r.id, amount: v[r.id], color: r.data.color, iconAssetId: r.data.iconAssetId, label: r.name });
    }
  }
  return out;
}

/** Keyword names from a keywords field. */
export function keywordNames(card: CardLike, fieldId: string | null, snap: SetupSnapshot): string[] {
  const ty = cardType(snap, card.cardTypeId)?.data;
  const f = fieldId ? field(ty, fieldId) : ty?.fields.find((x) => x.kind === "keywords");
  if (!f) return [];
  const raw = card.values[f.id];
  const entries = Array.isArray(raw) ? raw : raw ? [raw] : [];
  return entries
    .map((x) => {
      if (typeof x === "string") return snap.keywords.find((k) => k.id === x)?.name ?? "";
      if (x && typeof x === "object" && "id" in x) {
        const e = x as { id: unknown; values?: Record<string, unknown> };
        const name = snap.keywords.find((k) => k.id === e.id)?.name ?? "";
        const vals = Object.values(e.values ?? {}).map(String);
        return name ? [name, ...vals].join(" ") : "";
      }
      return "";
    })
    .filter(Boolean);
}

/** The number a symbols component draws: from `fieldId`, or the first number field. */
export function symbolCount(card: CardLike, fieldId: string | null, snap: SetupSnapshot): number | "X" | null {
  const ty = cardType(snap, card.cardTypeId)?.data;
  const f = fieldId ? field(ty, fieldId) : ty?.fields.find((x) => x.kind === "number");
  if (!f || f.kind !== "number") return null;
  const v = card.values[f.id];
  if (isX(v)) return "X";
  return typeof v === "number" && Number.isFinite(v) ? Math.max(0, Math.floor(v)) : null;
}

/** The image asset a component shows (card field, else fixed asset). */
export function imageAsset(c: Component, card: CardLike): string | null {
  if (c.imageField) {
    const v = card.values[c.imageField];
    if (typeof v === "string" && v) return v;
  }
  return c.imageAssetId;
}

export const FONT_STACKS: Record<string, string> = {
  sans: "'Segoe UI', 'Helvetica Neue', Arial, 'Noto Sans', sans-serif",
  serif: "Georgia, 'Times New Roman', 'Noto Serif', serif",
  mono: "Consolas, 'Courier New', 'Noto Sans Mono', monospace",
};

/** CSS font-family for a [font=…] run: a built-in family or an imported font's asset id. */
export function runFamily(font: string | undefined, base: string): string {
  if (!font) return base;
  const builtin = FONT_STACKS[font.toLowerCase()];
  return builtin ?? `'cf-${font}', ${base}`;
}

/** CSS font-family for a component font. */
export function fontFamily(f: { assetId: string | null; family: string }): string {
  return f.assetId ? `'cf-${f.assetId}', ${FONT_STACKS[f.family] ?? FONT_STACKS.sans}` : FONT_STACKS[f.family] ?? FONT_STACKS.sans;
}
