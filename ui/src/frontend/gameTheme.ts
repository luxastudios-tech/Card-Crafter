// One look for the whole game: menus, shops, campaign maps, pack opening and
// the table change together. No React here, so it is easy to test.
import type { Block, FrontEnd, GameRules, PackLook, Screen, TableTheme } from "../api/types";
import { DEFAULT_PACK_LOOK } from "../packs/model";
import { LOOKS, withLook, type Look } from "./templates";

const parts = (c: string) => [1, 3, 5].map((i) => parseInt(c.slice(i, i + 2), 16));
/** `share` of `b` in `a`; both `#rrggbb`. */
export const mix = (a: string, b: string, share: number) => {
  const [x, y] = [parts(a), parts(b)];
  return `#${x.map((v, i) => Math.round(v + (y[i] - v) * share).toString(16).padStart(2, "0")).join("")}`;
};

/** The table in the colors of a look. */
export function tableColors(l: Look): Pick<TableTheme, "backgroundColor" | "matColor" | "zoneColor" | "zoneBorderColor" | "textColor" | "accentColor" | "barColor" | "buttonColor" | "buttonTextColor" | "infoColor" | "handColor"> {
  const t = l.theme;
  const bg = t.backgroundColor!;
  const panel = t.panelColor!;
  const accent = t.accentColor!;
  return {
    backgroundColor: bg,
    matColor: mix(bg, panel, 0.6),
    zoneColor: panel,
    zoneBorderColor: mix(panel, accent, 0.45),
    textColor: t.textColor!,
    accentColor: accent,
    barColor: panel,
    buttonColor: t.button!.color ?? panel,
    buttonTextColor: t.button!.textColor ?? t.textColor!,
    infoColor: panel,
    handColor: mix(bg, panel, 0.3),
  };
}

/** A pack without a picture in the colors of a look. */
export const packColors = (l: Look): Pick<PackLook, "color" | "color2" | "textColor"> => {
  const b = l.theme.button!;
  return { color: b.color ?? l.theme.panelColor!, color2: mix(b.color ?? l.theme.panelColor!, l.theme.accentColor!, 0.5), textColor: b.textColor ?? l.theme.textColor! };
};

/** Every color a look has given a part, so another look can take its place. */
const given = <T extends object>(make: (l: Look) => T, key: keyof T) => new Set(LOOKS.map((l) => make(l)[key] as string));

/** The colors of `next`, except where the creator chose another one. */
function paint<T extends object, N extends object>(old: T, next: N, make: (l: Look) => N, all: boolean, more: Partial<N> = {}): T {
  const out = { ...old } as Record<string, unknown>;
  for (const k of Object.keys(next) as (keyof N)[]) {
    const was = out[k as string];
    if (all || !was || was === more[k] || given(make, k).has(was as string)) out[k as string] = next[k];
  }
  return out as T;
}

/** Without colors of its own a screen follows the theme. */
function plainScreen<T extends Screen | undefined>(s: T): T {
  if (!s) return s;
  const { backgroundColor: _b, ...rest } = s;
  return {
    ...rest,
    blocks: s.blocks?.map((b): Block => {
      if ("style" in b && b.style) {
        const { color: _c, textColor: _t, borderColor: _o, hoverColor: _h, ...style } = b.style;
        return { ...b, style } as Block;
      }
      if (b.kind === "text") {
        const { color: _c, ...text } = b;
        return text as Block;
      }
      if (b.kind === "gifts") {
        const { color: _c, days, ...part } = b;
        const { fill: _f, border: _b, readyFill: _r, readyBorder: _o, ...shape } = days ?? {};
        return (days ? { ...part, days: shape } : part) as Block;
      }
      return b;
    }),
  } as T;
}

/**
 * The whole game in one look. What the creator colored by hand stays unless
 * `all`; pictures, fonts, layouts and everything players own always stay.
 */
export function restyle(rules: GameRules, l: Look, all = false): GameRules {
  const out: GameRules = { ...rules };
  let front: FrontEnd = withLook(rules.frontEnd ?? {}, l);
  if (all) {
    front = { ...front, ...(front.screens ? { screens: front.screens.map(plainScreen) } : {}), ...(front.gifts ? { gifts: plainScreen(front.gifts) } : {}) };
    if (front.menu) {
      const { color: _c, ...menu } = front.menu;
      front.menu = menu;
    }
  }
  out.frontEnd = front;
  out.table = { ...rules.table, theme: paint(rules.table?.theme ?? {}, tableColors(l), tableColors, all) };
  if (rules.packs?.packs) out.packs = { ...rules.packs, packs: rules.packs.packs.map((p) => ({ ...p, look: p.look.imageAssetId && p.look.imageFit !== "window" ? p.look : paintPack(p.look, l, all) })) };
  if (all && rules.campaigns) {
    out.campaigns = {
      ...rules.campaigns,
      ...(rules.campaigns.list
        ? {
            list: rules.campaigns.list.map((c) => {
              const { color: _c, ...paths } = c.paths ?? { style: "solid" as const };
              return { ...c, map: plainScreen(c.map), ...(c.paths ? { paths } : {}), stops: c.stops?.map(({ color: _s, ...s }) => (s.screen ? { ...s, screen: plainScreen(s.screen) } : s)) };
            }),
          }
        : {}),
      ...(rules.campaigns.shops ? { shops: rules.campaigns.shops.map((s) => (s.screen ? { ...s, screen: plainScreen(s.screen) } : s)) } : {}),
    };
  }
  return out;
}

const paintPack = (look: PackLook, l: Look, all: boolean): PackLook => {
  // Several packs are told apart by their colors, so only all three together count as untouched.
  const plain = look.color === DEFAULT_PACK_LOOK.color && look.color2 === DEFAULT_PACK_LOOK.color2;
  const known = LOOKS.some((x) => packColors(x).color === look.color && packColors(x).color2 === look.color2);
  return all || plain || known ? { ...look, ...packColors(l) } : look;
};

/** The look a game wears now, if it is one of ours. */
export const currentLook = (rules: GameRules) => LOOKS.find((l) => l.theme.backgroundColor === rules.frontEnd?.theme?.backgroundColor && l.theme.accentColor === rules.frontEnd?.theme?.accentColor);
