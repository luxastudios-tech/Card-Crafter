import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { config, info, projectView } from "./test/fixtures";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";
import { SHAPES, type Asset, type CardQuery, type Component, type TemplateData } from "./api/types";
import { paintColors } from "./render/resolve";
import { CardSvg } from "./render/CardSvg";
import { shapePath } from "./render/shapes";
import { align, bounds, cloneInto, distribute, pasteInto, readClipboard, copyToClipboard, withGroup } from "./templates/arrange";
import { FRAME_STYLES, GENRE_FRAMES, baseComponent, emptyTemplate, fixed, normalizeTemplate, sampleCard, starterLayout } from "./templates/model";

const mockApi = vi.hoisted(() => ({
  getAppInfo: vi.fn(),
  getConfig: vi.fn(),
  currentProject: vi.fn(),
  listAssets: vi.fn(),
  getSetup: vi.fn(),
  queryCards: vi.fn(),
  saveSetupItem: vi.fn(),
  logFrontendError: vi.fn(),
}));

vi.mock("./api/client", async (orig) => {
  const actual = await orig<typeof import("./api/client")>();
  return { ...actual, api: mockApi };
});
vi.mock("./api/dialogs", () => ({ dialogs: {} }));

import { App } from "./App";

const snap = demoSnapshot();
const cards = demoCards();
const unitFrame = snap.templates.find((t) => t.name === "Unit frame")!;
const unit = snap.cardTypes.find((t) => t.name === "Unit")!;
const ctx = { snap, assetHref: (id: string) => `asset://${id}` };

beforeEach(() => {
  Object.values(mockApi).forEach((f) => f.mockReset());
  localStorage.clear();
  mockApi.getAppInfo.mockResolvedValue(info);
  mockApi.getConfig.mockResolvedValue(config);
  mockApi.currentProject.mockResolvedValue(projectView);
  mockApi.listAssets.mockResolvedValue([]);
  mockApi.getSetup.mockResolvedValue(snap);
  mockApi.queryCards.mockImplementation(async (q: CardQuery) => {
    let list = [...cards];
    if (q.ids) list = list.filter((c) => q.ids!.includes(c.id));
    return { cards: list, total: list.length };
  });
  mockApi.logFrontendError.mockResolvedValue(undefined);
});

const box = (id: string, x: number, y: number, w = 10, h = 10) => baseComponent({ id, kind: "shape", x, y, w, h });

describe("richer drawing", () => {
  it("has an outline for every built-in shape", () => {
    for (const s of SHAPES) {
      const d = shapePath(s, 0, 0, 100, 100);
      if (s === "rect" || s === "ellipse" || s === "custom") expect(d).toBeNull();
      else expect(d).toMatch(/^M.*Z$/);
    }
  });

  it("draws gradients, shadows, text outlines and icon shapes", () => {
    const t: TemplateData = {
      ...emptyTemplate(750, 1050),
      components: [
        baseComponent({ id: "badge", kind: "shape", shape: "shield", fill: fixed("#ff0000"), gradient: { stops: [fixed("#000000")], angle: 90, sharp: false }, shadow: { color: fixed("#000000"), blur: 8, x: 0, y: 4, opacity: 0.5 } }),
        baseComponent({ id: "icon", kind: "shape", shape: "custom", shapeAssetId: "icon-1", fill: { type: "element", fallback: "#888888" } }),
        baseComponent({ id: "title", kind: "text", text: "Hello", font: { ...baseComponent({ id: "x", kind: "text" }).font, outline: fixed("#000000"), outlineWidth: 3, letterSpacing: 2 } }),
      ],
    };
    const { container } = render(<CardSvg template={t} card={sampleCard(snap, unit)} ctx={ctx} />);
    const badge = container.querySelector('[data-component="badge"]')!;
    expect(badge.querySelector("linearGradient stop")).not.toBeNull();
    expect(badge.querySelector("feDropShadow")).not.toBeNull();
    expect(badge.querySelector("path")!.getAttribute("fill")).toMatch(/^url\(#g-/);
    const icon = container.querySelector('[data-component="icon"]')!;
    expect(icon.querySelector("mask image")!.getAttribute("href")).toBe("asset://icon-1");
    expect(icon.querySelector("rect[mask]")).not.toBeNull();
    const text = container.querySelector('[data-component="title"] text')!;
    expect(text.getAttribute("stroke")).toBe("#000000");
    expect(text.getAttribute("paint-order")).toBe("stroke");
    expect(text.getAttribute("letter-spacing")).toBe("2");
  });

  it("blends or splits up to 5 colors, and follows every element of the card", () => {
    const warden = cards.find((c) => c.name === "Tide Warden")!;
    const water = snap.elements.find((e) => e.name === "Water")!.data.color;
    const earth = snap.elements.find((e) => e.name === "Earth")!.data.color;
    expect(paintColors({ type: "elements", fallback: "#000000" }, warden, snap)).toEqual([water, earth]);
    expect(paintColors({ type: "elements", fallback: "#123456" }, cards.find((c) => c.name === "Iron Blade")!, snap)).toEqual(["#123456"]);
    const t = (fill: Component["fill"], gradient: Component["gradient"]): TemplateData => ({ ...emptyTemplate(750, 1050), components: [baseComponent({ id: "bg", kind: "shape", fill, gradient })] });
    const stops = (tpl: TemplateData, card = warden) => {
      const { container, unmount } = render(<CardSvg template={tpl} card={card} ctx={ctx} />);
      const out = [...container.querySelectorAll('[data-component="bg"] linearGradient stop')].map((s) => `${s.getAttribute("offset")}:${s.getAttribute("stop-color")}`);
      unmount();
      return out;
    };
    expect(stops(t({ type: "elements", fallback: "#000000" }, null))).toEqual([`0:${water}`, `1:${earth}`]);
    expect(stops(t({ type: "elements", fallback: "#000000" }, { stops: [], angle: 90, sharp: true }))).toEqual([`0:${water}`, `0.5:${water}`, `0.5:${earth}`, `1:${earth}`]);
    const five = [1, 2, 3, 4, 5, 6].map((n) => fixed(`#00000${n}`));
    expect(stops(t(five[0], { stops: five.slice(1), angle: 90, sharp: false }))).toHaveLength(5);
    // Older templates stored one "to" color.
    expect(normalizeTemplate({ components: [{ id: "a", kind: "shape", gradient: { to: fixed("#ffffff"), angle: 45 } } as never] }).components[0].gradient).toEqual({ stops: [fixed("#ffffff")], angle: 45, sharp: false });
  });

  it("builds every frame style from a card type's fields", () => {
    for (const fs of FRAME_STYLES) {
      const comps = starterLayout(unit, 750, 1050, fs.id);
      expect(new Set(comps.map((c) => c.id)).size).toBe(comps.length);
      expect(comps.some((c) => c.field === "name")).toBe(true);
      expect(comps.some((c) => c.kind === "image")).toBe(true);
      for (const c of comps) {
        expect(c.x).toBeGreaterThanOrEqual(-1);
        expect(c.x + c.w).toBeLessThanOrEqual(751);
        expect(c.y + c.h).toBeLessThanOrEqual(1051);
      }
    }
  });
});

describe("genre frame styles", () => {
  const warden = cards.find((c) => c.name === "Tide Warden")!;
  const water = snap.elements.find((e) => e.name === "Water")!.data.color;
  const earth = snap.elements.find((e) => e.name === "Earth")!.data.color;

  it("are offered with the other frame styles", () => {
    expect(GENRE_FRAMES.map((g) => g.label)).toEqual(["Grimoire", "Duelist", "Wildlands"]);
    for (const g of GENRE_FRAMES) expect(FRAME_STYLES.some((fs) => fs.id === g.id)).toBe(true);
  });

  it("color the frame, plates and panels from every element of the card", () => {
    const main: Record<string, string[]> = {
      grimoire: ["Frame", "Name plate", "Type plate", "Text box", "Power box"],
      duelist: ["Card color", "Name box", "Text box"],
      wildlands: ["Body", "Footer rule"],
    };
    for (const g of GENRE_FRAMES) {
      const comps = starterLayout(unit, 750, 1050, g.id);
      for (const name of main[g.id]) {
        const c = comps.find((x) => x.name === name)!;
        expect(c, `${g.id} ${name}`).toBeDefined();
        expect(c.fill?.type).toBe("elements");
        // A two-element card shows both colors, side by side or diagonally.
        expect(paintColors(c.fill, warden, snap)).toEqual([water, earth]);
        // Pale panels are a light layer over the same colors, grouped with it.
        const tint = comps.find((x) => x.name === `${name} tint`);
        if (tint) {
          expect(tint.group).toBe(c.group);
          expect(tint.opacity).toBeGreaterThan(0);
          expect(tint.opacity).toBeLessThan(1);
        }
      }
      // Drawn: the frame's gradient carries both element colors.
      const tpl = { ...emptyTemplate(750, 1050), components: comps };
      const { container, unmount } = render(<CardSvg template={tpl} card={warden} ctx={ctx} />);
      const frame = comps.find((x) => x.name === main[g.id][0])!;
      const stops = [...container.querySelectorAll(`[data-component="${frame.id}"] linearGradient stop`)].map((st) => st.getAttribute("stop-color"));
      expect(stops).toEqual(expect.arrayContaining([water, earth]));
      unmount();
    }
  });

  it("place stats and costs only when the card type has them", () => {
    const spell = snap.cardTypes.find((t) => t.name === "Spell")!;
    for (const g of GENRE_FRAMES) {
      const comps = starterLayout(spell, 750, 1050, g.id);
      expect(comps.some((c) => c.kind === "cost")).toBe(true);
      expect(comps.some((c) => c.name === "Power box" || c.name === "Stats" || c.field === "attack" || c.field === "health")).toBe(false);
      const unitComps = starterLayout(unit, 750, 1050, g.id);
      expect(unitComps.some((c) => c.text.includes("{attack}") || c.field === "attack")).toBe(true);
    }
    // Scaled to another size, everything stays on the card.
    for (const g of GENRE_FRAMES) {
      for (const c of starterLayout(unit, 525, 750, g.id)) {
        expect(c.x + c.w).toBeLessThanOrEqual(526);
        expect(c.y + c.h).toBeLessThanOrEqual(751);
      }
    }
  });
});

describe("token frame style", () => {
  it("is offered, shows a TOKEN banner and stats, and leaves out cost and rarity", () => {
    expect(FRAME_STYLES.some((fs) => fs.id === "token" && fs.label === "Token")).toBe(true);
    const comps = starterLayout(unit, 750, 1050, "token");
    expect(comps.find((c) => c.name === "Token banner")?.text).toBe("Token");
    expect(comps.some((c) => c.kind === "image")).toBe(true);
    expect(comps.some((c) => c.field === "name")).toBe(true);
    expect(comps.some((c) => c.field === "attack")).toBe(true);
    expect(comps.some((c) => c.kind === "cost")).toBe(false);
    expect(comps.some((c) => c.fill?.type === "rarity")).toBe(false);
    for (const [w, h] of [[750, 1050], [525, 750]]) {
      for (const c of starterLayout(unit, w, h, "token")) {
        expect(c.x).toBeGreaterThanOrEqual(0);
        expect(c.x + c.w, c.name).toBeLessThanOrEqual(w + 1);
        expect(c.y + c.h, c.name).toBeLessThanOrEqual(h + 1);
      }
    }
    const tpl = { ...emptyTemplate(750, 1050), components: comps };
    const { container, unmount } = render(<CardSvg template={tpl} card={cards.find((c) => c.name === "Tide Warden")!} ctx={ctx} />);
    expect(container.textContent).toContain("TOKEN");
    expect(container.textContent).toContain("Tide Warden");
    unmount();
  });
});

describe("arranging layers", () => {
  it("aligns to a box and spaces evenly", () => {
    const list = [box("a", 0, 0), box("b", 50, 20, 20), box("c", 200, 5)];
    expect(bounds(list)).toEqual({ x: 0, y: 0, w: 210, h: 30 });
    expect(align(list, "right", bounds(list)).map((c) => c.x)).toEqual([200, 190, 200]);
    expect(align(list, "vcenter", bounds(list)).map((c) => c.y)).toEqual([10, 10, 10]);
    // Gaps: total span 210, sizes 40, so 85 between each.
    expect(distribute(list, "x").map((c) => c.x)).toEqual([0, 95, 200]);
    const locked = { ...list[1], locked: true };
    expect(align([list[0], locked], "left", { x: 99, y: 0, w: 1, h: 1 }).map((c) => c.x)).toEqual([99, 50]);
  });

  it("copies with fresh keys and fresh groups, and drops files from another project", () => {
    const doc = { ...emptyTemplate(750, 1050), components: [{ ...box("a", 0, 0), group: "group_1" }, { ...box("b", 5, 5), group: "group_1" }] };
    expect(withGroup(doc, "a")).toEqual(["a", "b"]);
    const copies = cloneInto(doc, doc.components, 20);
    expect(copies.map((c) => c.id)).toEqual(["a_2", "b_2"]);
    expect(copies[0].group).toBe("group_2");
    expect(copies[1].group).toBe("group_2");
    expect(copies[0].x).toBe(20);

    copyToClipboard([{ ...box("pic", 0, 0), kind: "image", imageAssetId: "missing" }, { ...box("ico", 0, 0), shape: "custom", shapeAssetId: "kept" }]);
    const clip = readClipboard()!;
    const assets = [{ id: "kept" } as Asset];
    const out = pasteInto(doc, clip, assets, false);
    expect(out.dropped).toBe(1);
    expect(out.components[0].imageAssetId).toBeNull();
    expect(out.components[1].shapeAssetId).toBe("kept");
  });
});

describe("designer editing tools", () => {
  it("selects several layers, groups them, copies and pastes", async () => {
    const user = userEvent.setup();
    window.location.hash = `#/templates/${unitFrame.id}`;
    render(<App />);
    expect(await screen.findByRole("heading", { name: "Unit frame" })).toBeInTheDocument();
    const layers = screen.getByRole("list", { name: "Layers" });
    const count = within(layers).getAllByRole("listitem").length;
    await user.click(within(layers).getByRole("button", { name: "Name" }));
    await user.keyboard("{Shift>}");
    await user.click(within(layers).getByRole("button", { name: "Name bar" }));
    await user.keyboard("{/Shift}");
    const props = screen.getByRole("complementary", { name: "Properties" });
    expect(within(props).getByText("2 layers selected")).toBeInTheDocument();

    await user.click(within(props).getByRole("button", { name: "Group (Ctrl+G)" }));
    expect(within(props).getByText(/These layers form group 1/)).toBeInTheDocument();
    await user.click(within(props).getByRole("button", { name: "⇤ Left" }));

    await user.click(within(props).getByRole("button", { name: "Copy" }));
    await user.click(screen.getByRole("button", { name: "Paste (2)" }));
    expect(within(layers).getAllByRole("listitem")).toHaveLength(count + 2);

    mockApi.saveSetupItem.mockImplementation(async (_k: string, item: { data: TemplateData }) => ({ ...unitFrame, data: item.data }));
    await user.click(screen.getByRole("button", { name: "Save draft" }));
    await waitFor(() => expect(mockApi.saveSetupItem).toHaveBeenCalled());
    const saved = mockApi.saveSetupItem.mock.calls[0][1].data as TemplateData;
    const groups = new Set(saved.components.map((c) => c.group).filter(Boolean));
    expect(groups).toEqual(new Set(["group_1", "group_2"]));
    const name = saved.components.find((c) => c.id === "name")!;
    const bar = saved.components.find((c) => c.id === "name_bar")!;
    expect(name.x).toBe(bar.x);
  });
});
