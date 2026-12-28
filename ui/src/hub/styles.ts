// The styles of the ready-drawn front end (`rules.frontEnd.hub.style`): colors,
// letters, button shapes, an emblem and the usual pictures, made to go
// together. A game without one keeps the first look of Realms. A style is a
// turn of the usual colors (styles/hub-colors.css): lightness stays, so words
// are as readable in every style. No React here.
import type { CSSProperties } from "react";
import usual from "../styles/hub-colors.css?raw";
import type { Card, FrontEnd, PackLook, SetupSnapshot } from "../api/types";
import { cardType, elementIds } from "../render/resolve";
import type { HubTab } from "./types";

/** What becomes of one family of colors: its hue, how strong it is, and how much lighter. */
interface Turn {
  hue: number;
  chroma: number;
  light?: number;
}
export interface HubStyle {
  id: string;
  name: string;
  /** In a few words, for the creator. */
  about: string;
  night?: Turn;
  metal?: Turn;
  fire?: Turn;
  /** Letters of headings, and how large they run beside the usual ones. */
  head: { font: string; size: number };
  shape: "gem" | "round" | "cut" | "plate";
  emblem: Emblem;
  /** Two pairs of colors for packs nobody has colored yet. */
  packs: [Pair, Pair];
  backgrounds: Record<HubTab, string>;
}
type Pair = [string, string];
export type Emblem = "star" | "flame" | "leaf" | "flake" | "moon" | "orbit" | "sun";

const scenes = (home: string, play: string, shop: string, decks: string, packs: string, events: string): Record<HubTab, string> => ({ home, play, shop, decks, packs, events, profile: decks });
const GRENZE = { font: '"Grenze", Georgia, serif', size: 1 };
const CINZEL = { font: '"Cinzel", Georgia, serif', size: 0.8 };
const OXANIUM = { font: '"Oxanium", "Segoe UI", sans-serif', size: 0.84 };
const LILITA = { font: '"Lilita One", "Segoe UI", sans-serif', size: 0.88 };

export const HUB_STYLES: HubStyle[] = [
  { id: "gilded", name: "Gilded", about: "Gold on midnight blue. Classic fantasy.", head: GRENZE, shape: "gem", emblem: "star", packs: [["#26408b", "#d9a653"], ["#7a1f3d", "#f0b429"]], backgrounds: scenes("home", "play", "arcane", "forest", "dawn", "frost") },
  { id: "ember", name: "Emberforge", about: "Copper, smoke and glowing coals.", night: { hue: 32, chroma: 0.75 }, metal: { hue: 66, chroma: 1 }, fire: { hue: 42, chroma: 1.1 }, head: CINZEL, shape: "plate", emblem: "flame", packs: [["#a8321a", "#f08a2c"], ["#3a2233", "#c9803a"]], backgrounds: scenes("ember", "riftlands", "dawn", "home", "ember", "riftlands") },
  { id: "wild", name: "Wildwood", about: "Old brass and deep forest green.", night: { hue: 160, chroma: 0.95 }, metal: { hue: 92, chroma: 0.8 }, fire: { hue: 142, chroma: 0.85, light: 0.02 }, head: GRENZE, shape: "round", emblem: "leaf", packs: [["#2c6e3f", "#c9b45a"], ["#5a4a1f", "#d9c06a"]], backgrounds: scenes("forest", "gloom", "morning", "gloom", "forest", "morning") },
  { id: "frost", name: "Frostbound", about: "Silver and ice under the northern lights.", night: { hue: 250, chroma: 1.25 }, metal: { hue: 235, chroma: 0.32 }, fire: { hue: 238, chroma: 0.85, light: 0.02 }, head: CINZEL, shape: "gem", emblem: "flake", packs: [["#2a6fb0", "#9fd8f0"], ["#3b3f73", "#c9d4ee"]], backgrounds: scenes("frost", "peak", "home", "peak", "frost", "frost") },
  { id: "moon", name: "Moonveil", about: "Violet night, rose silver and magic.", night: { hue: 298, chroma: 1.5 }, metal: { hue: 335, chroma: 0.5 }, fire: { hue: 328, chroma: 1 }, head: GRENZE, shape: "round", emblem: "moon", packs: [["#6a35a8", "#e58ac8"], ["#2c2a66", "#c9a4e6"]], backgrounds: scenes("arcane", "riftlands", "home", "arcane", "arcane", "frost") },
  { id: "signal", name: "Signal", about: "Clean lines and cyan light. Science fiction.", night: { hue: 262, chroma: 0.7 }, metal: { hue: 205, chroma: 0.85 }, fire: { hue: 218, chroma: 0.78, light: 0.03 }, head: OXANIUM, shape: "cut", emblem: "orbit", packs: [["#146a8a", "#3fd6e0"], ["#3a2f7a", "#8f8cf0"]], backgrounds: scenes("play", "riftlands", "arcane", "play", "riftlands", "frost") },
  { id: "sunny", name: "Sunny", about: "Bright, round and cheerful.", night: { hue: 262, chroma: 2, light: 0.09 }, metal: { hue: 88, chroma: 1.05, light: 0.03 }, fire: { hue: 52, chroma: 1, light: 0.05 }, head: LILITA, shape: "round", emblem: "sun", packs: [["#1f86d8", "#ffd34a"], ["#e0457a", "#ffb84a"]], backgrounds: scenes("morning", "forest", "morning", "forest", "dawn", "peak") },
];

/** `Hub.style` of new games: the style that goes with the game's elements. */
export const AUTO = "auto";

/** The style that goes with a color, by its hue. */
export function styleOfColor(color: string | undefined): string {
  if (!color || !/^#[0-9a-f]{6}/i.test(color)) return "gilded";
  const { c, h } = toLch(color.slice(0, 7));
  if (c < 0.04) return "gilded";
  return h < 8 || h >= 278 ? "moon" : h < 72 ? "ember" : h < 112 ? "gilded" : h < 185 ? "wild" : "frost";
}

/** A card's elements: the ones it has, or in a game that only pays with them, the ones it costs. */
export function elementsOf(card: Card, snap: SetupSnapshot): string[] {
  const own = elementIds(card, snap);
  if (own.length) return own;
  const cost = cardType(snap, card.cardTypeId)?.data.fields.find((f) => f.kind === "elementCost");
  return cost ? elementIds(card, snap, cost.id) : [];
}

/** The style that goes with the element most cards have; the first of the game's list when several do. */
export function autoStyle(snap: SetupSnapshot, cards: Card[]): string {
  const uses = new Map<string, number>();
  for (const c of cards) if (!c.deletedAt) for (const id of new Set(elementsOf(c, snap))) uses.set(id, (uses.get(id) ?? 0) + 1);
  const n = (id: string) => uses.get(id) ?? 0;
  const most = snap.elements.reduce<(typeof snap.elements)[number] | undefined>((best, e) => (!best || n(e.id) > n(best.id) ? e : best), undefined);
  return styleOfColor(most?.data.color);
}

/** The style of a game's ready-drawn screens; undefined: their first look. */
export function hubStyle(front: FrontEnd | undefined, snap: SetupSnapshot, cards: Card[]): HubStyle | undefined {
  const id = front?.hub?.style;
  if (!id) return undefined;
  const of = (x: string) => HUB_STYLES.find((s) => s.id === x);
  // A name from a newer version falls back to what suits the game.
  return of(id) ?? of(autoStyle(snap, cards)) ?? HUB_STYLES[0];
}


// ------------------------------------------------------------------- colors
export interface Lch {
  l: number;
  c: number;
  h: number;
}
export function toLch(hex: string): Lch {
  const [r, g, b] = [1, 3, 5].map((i) => {
    const v = parseInt(hex.slice(i, i + 2), 16) / 255;
    return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
  });
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459363 * b);
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  const A = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s;
  const B = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s;
  return { l: 0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s, c: Math.hypot(A, B), h: ((Math.atan2(B, A) * 180) / Math.PI + 360) % 360 };
}
function rgb({ l: L, c, h }: Lch): number[] {
  const a = c * Math.cos((h * Math.PI) / 180);
  const b = c * Math.sin((h * Math.PI) / 180);
  const l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3;
  const m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3;
  const s = (L - 0.0894841775 * a - 1.291485548 * b) ** 3;
  return [4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s, -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s, -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s];
}
/** The color, or the strongest one of its hue and lightness a screen can show. */
export function toHex(v: Lch): string {
  let { c } = v;
  while (c > 0.002 && rgb({ ...v, c }).some((x) => x < -0.0005 || x > 1.0005)) c *= 0.96;
  return `#${rgb({ ...v, c })
    .map((x) => {
      const y = Math.max(0, Math.min(1, x));
      return Math.round((y <= 0.0031308 ? y * 12.92 : 1.055 * y ** (1 / 2.4) - 0.055) * 255)
        .toString(16)
        .padStart(2, "0");
    })
    .join("")}`;
}

/** The usual colors by name, read from the style sheet that sets them. */
const USUAL_COLORS = [...usual.matchAll(/--((night|metal|fire)-\w+):\s*(#[0-9a-f]{6})/g)].map((m) => ({ name: `--${m[1]}`, family: m[2] as "night" | "metal" | "fire", at: toLch(m[3]) }));
/** Where each family lies in the usual colors; a color keeps a part of its distance. */
const MIDDLE = { night: 240, metal: 78, fire: 48 };

const made = new Map<string, CSSProperties>();
/** What a style sets on whatever holds the screens. */
export function styleVars(s: HubStyle | undefined): CSSProperties | undefined {
  if (!s) return undefined;
  const known = made.get(s.id);
  if (known) return known;
  const v: Record<string, string> = {};
  for (const { name, family, at } of USUAL_COLORS) {
    const t = s[family];
    if (t) v[name] = toHex({ l: Math.min(0.97, at.l + (t.light ?? 0)), c: at.c * t.chroma, h: (t.hue + (at.h - MIDDLE[family]) * 0.5 + 360) % 360 });
  }
  v["--style-head"] = s.head.font;
  v["--style-head-size"] = String(s.head.size);
  made.set(s.id, v as CSSProperties);
  return v as CSSProperties;
}
/** The classes of whatever holds the screens. */
export const styleClass = (s: HubStyle | undefined) => s && `styled shape-${s.shape}`;
/** One color of a style, for drawings. */
export const styleColor = (s: HubStyle, name: string) => (styleVars(s) as Record<string, string>)[name] ?? `var(${name})`;

// ------------------------------------------------------------ what suits what
const near = (a: number, b: number) => Math.abs(((a - b + 540) % 360) - 180);
/** The picture whose light comes closest to a color. */
const LIGHTS: [string, number][] = [["ember", 55], ["dawn", 85], ["forest", 128], ["gloom", 168], ["frost", 225], ["arcane", 312]];
export function sceneOfColor(color: string | undefined): string {
  if (!color || !/^#[0-9a-f]{6}/i.test(color)) return "peak";
  const at = toLch(color.slice(0, 7));
  if (at.c < 0.03) return at.l > 0.7 ? "morning" : "peak";
  return [...LIGHTS].sort((a, b) => near(a[1], at.h) - near(b[1], at.h))[0][0];
}
/** Always the same number for the same words. */
export function numberOf(id: string): number {
  let n = 7;
  for (let i = 0; i < id.length; i++) n = (Math.imul(n, 31) + id.charCodeAt(i)) >>> 0;
  return (n ^ (n >>> 15)) >>> 0;
}

/** The colors packs start with: a new one, and the three ready-made ones. */
const FIRST_COLORS = ["#3b5bdb#7048e8", "#26408b#0f8b8d", "#7a1f3d#f0b429", "#2f5c38#b6803c"];
/** The colors of a pack: the creator's, or the style's while nobody has picked any. */
export function packColors(look: PackLook, s: HubStyle): Pair {
  const n = FIRST_COLORS.indexOf(`${look.color}${look.color2}`.toLowerCase());
  if (n < 0) return [look.color, look.color2];
  return n === 2 ? s.packs[1] : n === 3 ? [s.packs[1][0], s.packs[0][1]] : s.packs[0];
}
