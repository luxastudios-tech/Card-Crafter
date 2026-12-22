import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { SetupSnapshot, StylePalette, TemplateData } from "./api/types";

const client = vi.hoisted(() => ({ api: { getSetup: vi.fn(), saveRules: vi.fn(async () => undefined) } }));
vi.mock("./api/client", async (orig) => ({ ...(await orig<object>()), api: client.api, assetUrl: (id: string) => `asset:${id}` }));

import { tableLookFor } from "./frontend/model";
import { CardSvg } from "./render/CardSvg";
import { applyStyle, linkMatching, plainColors, refreshLinks, StyleContext, styleKey, styleUses } from "./render/gameStyle";
import { ColorInput } from "./setup/controls";
import { StyleEditor } from "./setup/StyleEditor";
import { baseComponent, emptyTemplate } from "./templates/model";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";

const snap = demoSnapshot();
const style: StylePalette = {
  colors: [{ id: "fire", name: "Fire", color: "#112233" }],
  fonts: [
    { id: "titles", name: "Titles", assetId: "f1", family: "serif" },
    { id: "plain", name: "Plain", family: "mono" },
  ],
};
const withStyle = (s: StylePalette | undefined, more: object = {}): SetupSnapshot => ({ ...snap, rules: { ...snap.rules, style: s, ...more } });

describe("following the game's style", () => {
  it("fills in colors and fonts, keeps the last color without them, and leaves other data alone", () => {
    const theme = { matColor: "#c0392b@fire", zoneColor: "#ffffff", namedFont: "titles" };
    expect(applyStyle(theme, style)).toEqual({ matColor: "#112233", zoneColor: "#ffffff", namedFont: "titles", fontAssetId: "f1", fontFamily: undefined });
    expect(applyStyle(theme, undefined)).toEqual({ ...theme, matColor: "#c0392b" });
    expect(applyStyle({ namedFont: "plain", assetId: "x", family: "sans" }, style)).toEqual({ namedFont: "plain", assetId: null, family: "mono" });
    const other = { a: ["#ffffff", { b: 1 }], text: "write me at ana@fire" };
    expect(applyStyle(other, style)).toBe(other);
  });

  it("draws cards and tables with it", () => {
    const t: TemplateData = { ...emptyTemplate(), components: [baseComponent({ id: "a", kind: "shape", fill: { type: "fixed", color: "#c0392b@fire" } })] };
    const { container, rerender } = render(<CardSvg template={t} card={demoCards()[0]} ctx={{ snap: withStyle(style), assetHref: String }} />);
    const fill = () => container.querySelector('[data-component="a"] rect')!.getAttribute("fill");
    expect(fill()).toBe("#112233");
    rerender(<CardSvg template={t} card={demoCards()[0]} ctx={{ snap: withStyle({ colors: [{ id: "fire", name: "Fire", color: "#445566" }] }), assetHref: String }} />);
    expect(fill()).toBe("#445566");
    expect(tableLookFor({ ...snap.rules, style, table: { theme: { matColor: "#c0392b@fire" } } }, null)!.theme!.matColor).toBe("#112233");
  });

  it("connects matching colors but never words, and counts uses", () => {
    const { out, count } = linkMatching({ fill: "#112233", text: "#112233", other: "#ffffff" }, style);
    expect([out, count]).toEqual([{ fill: "#112233@fire", text: "#112233", other: "#ffffff" }, 1]);
    expect([...styleUses([out, { namedFont: "titles" }])]).toEqual([["color fire", 1], ["font titles", 1]]);
    expect(plainColors([{ a: "#FFFFFF", b: "#ffffff", c: "#000000" }])[0]).toEqual({ color: "#ffffff", uses: 2 });
    expect(refreshLinks({ a: "#c0392b@fire" }, style)).toEqual({ a: "#112233@fire" });
    expect([styleKey("Dark Gold!", []), styleKey("Dark gold", ["dark_gold"]), styleKey("金", [])]).toEqual(["dark_gold", "dark_gold_2", "style"]);
  });

  it("is offered next to a color only where a style applies", async () => {
    const onChange = vi.fn();
    const { rerender } = render(<ColorInput label="Mat" value="#ffffff" onChange={onChange} />);
    expect(screen.queryByLabelText("Mat from the style")).toBeNull();
    const inside = (value: string) => (
      <StyleContext.Provider value={style}>
        <ColorInput label="Mat" value={value} onChange={onChange} />
      </StyleContext.Provider>
    );
    rerender(inside("#ffffff"));
    await userEvent.selectOptions(screen.getByLabelText("Mat from the style"), "fire");
    expect(onChange).toHaveBeenLastCalledWith("#112233@fire");
    rerender(inside("#c0392b@fire"));
    await userEvent.selectOptions(screen.getByLabelText("Mat from the style"), "");
    expect(onChange).toHaveBeenLastCalledWith("#112233");
  });
});

describe("the Style tab", () => {
  beforeEach(() => vi.clearAllMocks());

  it("names a color the game uses and connects the table to it", async () => {
    const s = withStyle(undefined, { table: { theme: { matColor: "#123456" } } });
    client.api.getSetup.mockResolvedValue(s);
    render(<StyleEditor snap={{ ...s, templates: [] }} assets={[]} onSaved={async () => {}} />);
    await userEvent.click(screen.getByLabelText("Name #123456"));
    await userEvent.clear(screen.getByLabelText("Name of Color 1"));
    await userEvent.click(screen.getByRole("list", { name: "Style colors" }).querySelector("input")!);
    await userEvent.keyboard("Sea");
    await userEvent.click(screen.getByRole("button", { name: "Save style" }));
    const saved = (client.api.saveRules.mock.calls as unknown[][])[0][0] as typeof s.rules;
    expect(saved.style).toEqual({ colors: [{ id: "color_1", name: "Sea", color: "#123456" }] });
    expect(saved.table!.theme!.matColor).toBe("#123456@color_1");
  });
});
