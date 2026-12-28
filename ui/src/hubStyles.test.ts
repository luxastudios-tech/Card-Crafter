import { describe, expect, it } from "vitest";
import type { Card, PackLook, SetupSnapshot } from "./api/types";
import { sceneUrl } from "./hub/scenes";
import { AUTO, autoStyle, HUB_STYLES, hubStyle, packColors, sceneOfColor, styleOfColor, styleVars, toHex, toLch } from "./hub/styles";
import colors from "./styles/hub-colors.css?raw";
import hubCss from "./styles/hub.css?raw";
import screensCss from "./styles/hub-screens.css?raw";
import pagesCss from "./styles/hub-pages.css?raw";
import styledCss from "./styles/hub-styled.css?raw";
import tableCss from "./styles/realms-table.css?raw";
import { DEFAULT_PACK_LOOK } from "./packs/model";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";

const base = demoSnapshot();
const elements = (...colors: string[]) => ({ ...base, elements: colors.map((color, i) => ({ id: `e${i}`, name: color, data: { color } })) }) as unknown as SetupSnapshot;
const field = base.cardTypes.map((t) => ({ type: t.id, field: t.data.fields.find((f) => f.kind === "element") ?? t.data.fields.find((f) => f.kind === "elementCost")! })).find((x) => x.field)!;
const card = (id: string, element: string) => ({ id, name: id, cardTypeId: field.type, values: { [field.field.id]: field.field.kind === "elementCost" ? { [element]: 1 } : [element] } }) as unknown as Card;

/** How far two colors stand apart for the eye, 1 to 21. */
function contrast(a: string, b: string): number {
  const light = (hex: string) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255).map((v) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4)).reduce((n, v, i) => n + v * [0.2126, 0.7152, 0.0722][i], 0);
  const [x, y] = [light(a), light(b)].sort((p, q) => q - p);
  return (x + 0.05) / (y + 0.05);
}

describe("styles of the ready-drawn screens", () => {
  it("is none for a game without one, so its look stays", () => {
    expect(hubStyle(undefined, base, [])).toBeUndefined();
    expect(hubStyle({ enabled: true, hub: { enabled: true } }, base, demoCards())).toBeUndefined();
    expect(styleVars(undefined)).toBeUndefined();
  });

  it("follows the element most cards have", () => {
    const snap = elements("#d33a2c", "#2f7fd6");
    expect(autoStyle(snap, [])).toBe("ember");
    const cards = [card("a", "e0"), card("b", "e1"), card("c", "e1")];
    expect(hubStyle({ hub: { style: AUTO } }, snap, cards)?.id).toBe("frost");
    expect(autoStyle(snap, [{ ...cards[1], deletedAt: "2026-01-01" }, cards[0]])).toBe("ember");
    expect(autoStyle(elements(), [])).toBe("gilded");
    // A style a newer version brought.
    expect(hubStyle({ hub: { style: "later" } }, snap, cards)?.id).toBe("frost");
  });

  it("knows what goes with a color", () => {
    expect(["#d33a2c", "#e67e22", "#f1c40f", "#2e9e4f", "#19b5c9", "#2f6fd6", "#8e44ad", "#e0559a", "#8a8a8a"].map(styleOfColor)).toEqual(["ember", "ember", "gilded", "wild", "frost", "frost", "moon", "moon", "gilded"]);
    expect(styleOfColor(undefined)).toBe("gilded");
    for (const c of ["#d33a2c", "#2f6fd6", "#8e44ad", "#111111", undefined]) expect(sceneUrl(sceneOfColor(c))).toBeTruthy();
  });

  it("has every picture and readable words in every style", () => {
    for (const s of HUB_STYLES) {
      for (const scene of Object.values(s.backgrounds)) expect(sceneUrl(scene), `${s.id}: ${scene}`).toBeTruthy();
      const v = styleVars(s) as Record<string, string>;
      if (s.id !== "gilded") expect(Object.keys(v).length, s.id).toBeGreaterThan(50);
      const of = (name: string, usual: string) => v[name] ?? usual;
      expect(contrast(of("--metal-96", "#fbf1dd"), of("--night-18", "#08121c")), s.id).toBeGreaterThan(7);
      expect(contrast(of("--metal-88", "#ffcf7d"), of("--night-20", "#0b1722")), s.id).toBeGreaterThan(4.5);
    }
  });

  it("turns a color without changing how light it is", () => {
    for (const c of ["#0b1722", "#c99849", "#d9500f"]) expect(toHex(toLch(c))).toBe(c);
    expect(toLch(toHex({ ...toLch("#c99849"), h: 235 })).l).toBeCloseTo(toLch("#c99849").l, 1);
  });

  it("colors only packs nobody has colored", () => {
    const ember = HUB_STYLES.find((s) => s.id === "ember")!;
    expect(packColors(DEFAULT_PACK_LOOK, ember)).toEqual(ember.packs[0]);
    expect(packColors({ ...DEFAULT_PACK_LOOK, color: "#123456" } as PackLook, ember)).toEqual(["#123456", DEFAULT_PACK_LOOK.color2]);
  });

  it("uses no color name the usual colors do not have", () => {
    const known = new Set([...colors.matchAll(/(--(?:night|metal|fire)-\w+):/g)].map((m) => m[1]));
    expect(known.size).toBeGreaterThan(50);
    for (const [file, css] of Object.entries({ hubCss, screensCss, pagesCss, styledCss, tableCss })) for (const [, name] of css.matchAll(/var\((--(?:night|metal|fire)-\w+)/g)) expect(known.has(name), `${file}: ${name}`).toBe(true);
  });
});
