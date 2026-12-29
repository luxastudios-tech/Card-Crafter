import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { config, info, projectView } from "./test/fixtures";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";
import type { CardQuery, SetupSnapshot, TemplateData } from "./api/types";
import { componentText, costEntries, isVisible, keywordSegments, resolvePaint, scanKeywords, templateForCard } from "./render/resolve";
import { estimate, layoutText } from "./render/textLayout";
import { baseComponent, normalizeTemplate, sampleCard, starterLayout } from "./templates/model";
import { CardSvg } from "./render/CardSvg";

const mockApi = vi.hoisted(() => ({
  getAppInfo: vi.fn(),
  getConfig: vi.fn(),
  currentProject: vi.fn(),
  listAssets: vi.fn(),
  getSetup: vi.fn(),
  queryCards: vi.fn(),
  saveSetupItem: vi.fn(),
  deleteSetupItem: vi.fn(),
  publishTemplate: vi.fn(),
  templateVersions: vi.fn(),
  getTemplateVersion: vi.fn(),
  templateUpdatePreview: vi.fn(),
  applyTemplateVersion: vi.fn(),
  restoreTemplateVersion: vi.fn(),
  logFrontendError: vi.fn(),
}));

vi.mock("./api/client", async (orig) => {
  const actual = await orig<typeof import("./api/client")>();
  return { ...actual, api: mockApi };
});
vi.mock("./api/looks", async (orig) => {
  const { looksApi } = await orig<typeof import("./api/looks")>();
  return { looksApi: { ...looksApi, listFrames: async () => ({ frames: [], problems: [] }), templateFamilies: async () => [], variationBase: async () => null } };
});
vi.mock("./api/dialogs", () => ({ dialogs: {} }));

import { App } from "./App";

const snap = demoSnapshot();
const cards = demoCards();
const byName = (n: string) => cards.find((c) => c.name === n)!;
const idOf = (list: { id: string; name: string }[], n: string) => list.find((i) => i.name === n)!.id;
const unitFrame = snap.templates.find((t) => t.name === "Unit frame")!;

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

function go(hash: string) {
  window.location.hash = hash;
  return render(<App />);
}

describe("card rendering rules", () => {
  it("resolves element color from the first element, with a fallback", () => {
    const warden = byName("Tide Warden");
    const water = snap.elements.find((e) => e.name === "Water")!;
    expect(resolvePaint({ type: "element", fallback: "#000000" }, warden, snap)).toBe(water.data.color);
    expect(resolvePaint({ type: "element", fallback: "#123456" }, byName("Iron Blade"), snap)).toBe("#123456");
    const rare = snap.rarities.find((r) => r.name === "Rare")!;
    expect(resolvePaint({ type: "rarity", fallback: "#000000" }, byName("Stone Brute"), snap)).toBe(rare.data.color);
  });

  it("fills text from fields and formats, and hides components by rule or per card", () => {
    const blade = byName("Iron Blade");
    const equip = snap.templates.find((t) => t.name === "Artifact frame")!.data;
    const bonus = equip.components.find((c) => c.id === "bonus")!;
    expect(componentText(bonus, blade, snap)).toBe("+2");
    const typeLine = equip.components.find((c) => c.id === "type_line")!;
    expect(componentText(typeLine, byName("Tide Warden"), snap)).toBe("Unit  ·  Water / Earth");
    // Optional parts in [brackets] appear only when their fields have values.
    expect(componentText(typeLine, byName("Stone Brute"), snap)).toBe("Legendary Unit - Giant  ·  Earth");
    expect(componentText(typeLine, byName("Healing Rain"), snap)).toBe("Spell - Spirit  ·  Water");
    const spirit = { ...byName("Healing Rain"), values: { ...byName("Healing Rain").values, supertype: "Legendary" } };
    expect(componentText(typeLine, spirit, snap)).toBe("Legendary Spell - Spirit  ·  Water");
    // Several tags are kept apart by the template's separator (" * " unless set).
    const twoTags = { ...spirit, values: { ...spirit.values, subtypes: ["Spirit", "Storm"] } };
    expect(componentText(typeLine, twoTags, snap)).toBe("Legendary Spell - Spirit * Storm  ·  Water");
    expect(componentText(typeLine, twoTags, snap, " / ")).toBe("Legendary Spell - Spirit / Storm  ·  Water");
    const gem = equip.components.find((c) => c.id === "rarity")!;
    expect(isVisible(gem, blade, snap)).toBe(true);
    expect(isVisible(gem, { ...blade, values: { ...blade.values, rarity: undefined } }, snap)).toBe(false);
    expect(isVisible(gem, { ...blade, layout: { rarity: { hidden: true } } }, snap)).toBe(false);
  });

  it("finds {Keyword} in text, case-insensitively, and leaves other braces alone", () => {
    expect(keywordSegments("{rally 2}.", snap)).toEqual([{ text: "Rally 2", bold: true }, { text: "." }]);
    expect(scanKeywords("{Rally 2} {Rallying}", snap)).toEqual({ found: [snap.keywords.find((k) => k.name === "Rally")!.id], unknown: ["Rallying"] });
    expect(keywordSegments("Has {ranged} and {Burrowing}.", snap)).toEqual([
      { text: "Has " },
      { text: "Ranged", bold: true },
      { text: " and {Burrowing}." },
    ]);
  });

  it("lists element costs with the generic amount first", () => {
    const fire = idOf(snap.elements, "Fire");
    const ty = { ...snap.cardTypes[1], data: { ...snap.cardTypes[1].data, fields: [...snap.cardTypes[1].data.fields, { id: "mana", label: "Mana", kind: "elementCost" as const }] } };
    const s: SetupSnapshot = { ...snap, cardTypes: [snap.cardTypes[0], ty, snap.cardTypes[2]] };
    const card = { name: "X", cardTypeId: ty.id, values: { mana: { [fire]: 2, any: 1 } } };
    expect(costEntries(card, "mana", s).map((e) => [e.label, e.amount])).toEqual([
      ["Any", 1],
      ["Fire", 2],
    ]);
  });

  it("shrinks text to fit its box, down to the smallest size", () => {
    const font = { family: "sans", weight: 400, italic: false };
    const long = [{ text: "word ".repeat(80), bold: false }];
    const fit = layoutText(long, { size: 40, minSize: 10, autoShrink: true, lineHeight: 1.2, width: 400, height: 200, font }, (t, s, _f, b) => estimate(t, s, b));
    expect(fit.size).toBeLessThan(40);
    expect(fit.lines.length * fit.lineHeight).toBeLessThanOrEqual(200.5);
    expect(fit.overflow).toBe(false);
    const fixed = layoutText(long, { size: 40, minSize: 10, autoShrink: false, lineHeight: 1.2, width: 400, height: 200, font }, (t, s, _f, b) => estimate(t, s, b));
    expect(fixed.size).toBe(40);
    expect(fixed.overflow).toBe(true);
  });

  it("draws a card with its pinned template version", () => {
    const v2 = { ...unitFrame.data, cornerRadius: 1 };
    const s: SetupSnapshot = {
      ...snap,
      templateInfo: snap.templateInfo.map((i) => (i.id === unitFrame.id ? { ...i, latestVersion: 2 } : i)),
      templateVersions: [...snap.templateVersions, { templateId: unitFrame.id, version: 2, data: v2, note: "", createdAt: "" }],
    };
    expect(templateForCard({ ...byName("Ember Scout"), templateVersion: 1 }, s)?.version).toBe(1);
    expect(templateForCard({ ...byName("Ember Scout"), templateVersion: null }, s)?.data.cornerRadius).toBe(1);
    expect(templateForCard({ ...byName("Iron Blade"), templateId: unitFrame.id }, s)?.templateId).toBe(unitFrame.id);
  });

  it("draws a rarity symbol as the rarity's icon in one solid color, or its shape without an icon", () => {
    const rare = snap.rarities.find((r) => r.name === "Rare")!;
    const gem = baseComponent({ id: "gem", kind: "shape", shape: "diamond", x: 10, y: 10, w: 40, h: 40, fill: { type: "rarity", fallback: "#999999" }, stroke: { type: "fixed", color: "#000000" }, strokeWidth: 2, rarityIcon: true });
    const tpl: TemplateData = { description: "", width: 200, height: 280, cornerRadius: 0, background: null, components: [gem] };
    const ctx = { snap, assetHref: (id: string) => `asset://${id}` };
    const draw = (s: SetupSnapshot) => render(<CardSvg template={tpl} card={byName("Stone Brute")} ctx={{ ...ctx, snap: s }} />).container;

    // No icon: the diamond, in the rarity color.
    let svg = draw(snap);
    expect(svg.querySelector("[data-component=gem] path")?.getAttribute("fill")).toBe(rare.data.color);
    expect(svg.querySelector("[data-component=gem] mask")).toBeNull();

    // With an icon: its silhouette (alpha mask) filled with the rarity color, no border.
    const withIcon: SetupSnapshot = { ...snap, rarities: snap.rarities.map((r) => (r.id === rare.id ? { ...r, data: { ...r.data, iconAssetId: "skull" } } : r)) };
    svg = draw(withIcon);
    const g = svg.querySelector("[data-component=gem]")!;
    expect(g.querySelector("mask image")?.getAttribute("href")).toBe("asset://skull");
    const filled = g.querySelector("rect[mask]")!;
    expect(filled.getAttribute("fill")).toBe(rare.data.color);
    expect(g.querySelector("path")).toBeNull();

    // A shape that does not ask for the rarity icon keeps its shape.
    svg = render(<CardSvg template={{ ...tpl, components: [{ ...gem, rarityIcon: undefined }] }} card={byName("Stone Brute")} ctx={{ ...ctx, snap: withIcon }} />).container;
    expect(svg.querySelector("[data-component=gem] mask")).toBeNull();
  });

  it("builds a starter layout from a card type's fields", () => {
    const unit = snap.cardTypes.find((t) => t.name === "Unit")!;
    const comps = starterLayout(unit, 750, 1050);
    const fields = comps.map((c) => c.field ?? c.imageField).filter(Boolean);
    expect(fields).toEqual(expect.arrayContaining(["name", "cost", "art", "element", "keywords", "text", "attack", "health"]));
    expect(new Set(comps.map((c) => c.id)).size).toBe(comps.length);
    const sample = sampleCard(snap, unit);
    expect(sample.values.element).toHaveLength(2);
  });
});

describe("templates screens", () => {
  it("lists templates with their status", async () => {
    go("#/templates");
    expect(await screen.findByRole("heading", { name: "Templates" })).toBeInTheDocument();
    const list = screen.getByRole("list", { name: "Templates" });
    expect(within(list).getByText("Unit frame")).toBeInTheDocument();
    expect(within(list).getAllByText(/Default for Unit/)).toHaveLength(1);
  });

  it("creates a template from a card type and makes it the default", async () => {
    const user = userEvent.setup();
    go("#/templates");
    await user.click(await screen.findByRole("button", { name: "New template" }));
    const dialog = screen.getByRole("dialog", { name: "New template" });
    await user.type(within(dialog).getByLabelText("Name"), "Big frame");
    await user.selectOptions(within(dialog).getByLabelText("Card size"), "tarot");
    await user.click(within(dialog).getByLabelText(/Make it the default template for Unit/));
    mockApi.saveSetupItem.mockResolvedValueOnce({ ...unitFrame, id: "new-template", name: "Big frame" }).mockResolvedValueOnce(snap.cardTypes[0]);
    await user.click(within(dialog).getByRole("button", { name: "Create and open" }));
    const [kind, item] = mockApi.saveSetupItem.mock.calls[0];
    expect(kind).toBe("template");
    expect((item.data as TemplateData).height).toBe(1425);
    expect((item.data as TemplateData).components.length).toBeGreaterThan(8);
    expect(mockApi.saveSetupItem.mock.calls[1][1].data.templateId).toBe("new-template");
  });

  it("adds, edits and undoes components, then saves and publishes with an update preview", async () => {
    const user = userEvent.setup();
    go(`#/templates/${unitFrame.id}`);
    expect(await screen.findByRole("heading", { name: "Unit frame" })).toBeInTheDocument();
    const layers = screen.getByRole("list", { name: "Layers" });
    const count = within(layers).getAllByRole("listitem").length;

    await user.click(screen.getByRole("button", { name: "Card field" }));
    expect(within(layers).getAllByRole("listitem")).toHaveLength(count + 1);
    expect(screen.getByText("Unsaved changes")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Undo" }));
    expect(within(layers).getAllByRole("listitem")).toHaveLength(count);

    // Edit the rules text layer: bind it to the name field and turn it element-colored.
    await user.click(within(layers).getByRole("button", { name: "Rules text" }));
    const props = screen.getByRole("complementary", { name: "Properties" });
    await user.selectOptions(within(props).getByLabelText("Fill source"), "element");
    mockApi.saveSetupItem.mockImplementation(async (_k: string, item: { id: string; name: string; data: TemplateData }) => ({ ...unitFrame, data: item.data }));
    mockApi.getSetup.mockResolvedValue({
      ...snap,
      templateInfo: snap.templateInfo.map((i) => (i.id === unitFrame.id ? { ...i, hasDraftChanges: true } : i)),
    });
    await user.click(screen.getByRole("button", { name: "Save draft" }));
    const saved = mockApi.saveSetupItem.mock.calls[0][1].data as TemplateData;
    expect(saved.components.find((c) => c.id === "rules")!.fill).toEqual({ type: "element", fallback: "#888888" });

    // Publishing reports cards on the older version and offers the update.
    const outdated: SetupSnapshot = {
      ...snap,
      templateInfo: snap.templateInfo.map((i) => (i.id === unitFrame.id ? { ...i, latestVersion: 2, outdatedCount: 5 } : i)),
      templateVersions: [...snap.templateVersions, { templateId: unitFrame.id, version: 2, data: saved, note: "", createdAt: "" }],
    };
    mockApi.getSetup.mockResolvedValue(outdated);
    mockApi.publishTemplate.mockResolvedValue(2);
    mockApi.getTemplateVersion.mockResolvedValue({ templateId: unitFrame.id, version: 2, data: saved, note: "", createdAt: "" });
    const units = cards.filter((c) => c.cardTypeId === idOf(snap.cardTypes, "Unit"));
    mockApi.templateUpdatePreview.mockResolvedValue({
      templateId: unitFrame.id,
      version: 2,
      upToDate: 0,
      cards: units.map((c) => ({ cardId: c.id, name: c.name, fromVersion: 1, unusedAdjustments: [] })),
    });
    await user.click(screen.getByRole("button", { name: "Publish…" }));
    await user.type(screen.getByLabelText("Version note"), "Colored rules box");
    await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Publish" }));
    expect(mockApi.publishTemplate).toHaveBeenCalledWith(unitFrame.id, "Colored rules box");
    const update = await screen.findByRole("dialog", { name: "Update cards to version 2?" });
    await waitFor(() => expect(within(update).getAllByRole("img").length).toBe(units.length * 2));
    await user.click(within(update).getByLabelText(`Update ${units[0].name}`));
    mockApi.applyTemplateVersion.mockResolvedValue(units.length - 1);
    await user.click(within(update).getByRole("button", { name: `Update selected (${units.length - 1})` }));
    expect(mockApi.applyTemplateVersion).toHaveBeenCalledWith(unitFrame.id, 2, units.slice(1).map((c) => c.id));
  }, 15000); // a long flow: about 4 s on the Windows runner, over 5 s when it is busy

  it("normalizes raw template files", () => {
    const t = normalizeTemplate({ components: [{ id: "a", kind: "text" } as never] });
    expect(t.components[0].font.size).toBe(40);
    expect(t.width).toBe(750);
  });
});
