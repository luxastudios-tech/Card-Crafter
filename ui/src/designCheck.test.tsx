// The design checker: what it finds, what it leaves alone, and its screen.
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { CARD_BACK_KEY, CARD_VERSIONS_KEY, type Card, type Component, type TemplateData } from "./api/types";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";
import { config, info, projectView } from "./test/fixtures";

const names = ["getAppInfo", "getConfig", "currentProject", "listAssets", "getSetup", "queryCards", "listCards", "assetDataUrl", "logFrontendError"];
const mockApi = vi.hoisted(() => ({}) as Record<string, ReturnType<typeof vi.fn>>);
vi.mock("./api/client", async (orig) => ({ ...(await orig<typeof import("./api/client")>()), api: mockApi }));
vi.mock("./api/looks", () => ({ looksApi: { templateFamilies: async () => [], variationBase: async () => null } }));
vi.mock("./api/dialogs", () => ({ dialogs: {} }));

import { App } from "./App";
import { checkSide, contrast, group, picturesNeeded, sidesOf, type Swatch } from "./templates/designCheck";
import { baseComponent, emptyTemplate, fixed } from "./templates/model";

const snap = demoSnapshot();
const cards = demoCards();
const scout = cards.find((c) => c.name === "Ember Scout")!;
const doc = (...components: Component[]): TemplateData => ({ ...emptyTemplate(), background: fixed("#ffffff"), components });
const text = (over: Partial<Component> = {}, font: Partial<Component["font"]> = {}): Component => {
  const c = baseComponent({ id: "t", name: "Title", kind: "text", text: "Hello there", x: 100, y: 100, w: 500, h: 80, ...over });
  return { ...c, font: { ...c.font, size: 40, minSize: 40, color: fixed("#000000"), ...font } };
};
const box = (color: string, over: Partial<Component> = {}) => baseComponent({ id: "b", kind: "shape", x: 0, y: 0, w: 750, h: 1050, fill: fixed(color), ...over });
const kinds = (t: TemplateData, card: Card = scout, more = {}) => checkSide(t, card, snap, { minPoints: 5, ...more }).map((p) => p.kind);
/** A picture in one color. */
const plain = (r: number, g: number, b: number, a = 255): Swatch => ({ width: 100, height: 100, w: 1, h: 1, data: [r, g, b, a] });

describe("what the checker finds", () => {
  it("has nothing to say about clear text", () => {
    expect(kinds(doc(text()))).toEqual([]);
    expect(contrast([0, 0, 0], [255, 255, 255])).toBeCloseTo(21, 5);
  });

  it("finds small text at the size it is drawn, not the size it was given", () => {
    const small = checkSide(doc(text({}, { size: 16, minSize: 10 })), scout, snap, { minPoints: 5 });
    expect(small.map((p) => p.kind)).toEqual(["small"]);
    expect(small[0].value).toBeCloseTo(3.84);
    expect(kinds(doc(text({}, { size: 16, minSize: 10 })), scout, { minPoints: 3 })).toEqual([]);
    const shrunk = text({ text: "word ".repeat(80) }, { minSize: 4, autoShrink: true });
    expect(kinds(doc(shrunk))).toEqual(["small"]);
  });

  it("finds text that is cut off", () => {
    expect(kinds(doc(text({ text: "word ".repeat(80) })))).toContain("cut");
  });

  it("reads the color behind a text from the layers below it only", () => {
    const pale = text({}, { color: fixed("#f0f0f0") });
    expect(kinds(doc(pale))).toEqual(["contrast"]);
    expect(kinds(doc(box("#202020"), pale))).toEqual([]);
    expect(kinds(doc(pale, box("#202020", { y: 900, h: 100 })))).toEqual(["contrast"]);
    expect(kinds(doc(box("#202020", { opacity: 0.05 }), pale))).toEqual(["contrast"]);
    // Its own box counts, a hidden one does not.
    expect(kinds(doc({ ...pale, fill: fixed("#101010") }))).toEqual([]);
    expect(kinds(doc(box("#202020", { hidden: true }), pale))).toEqual(["contrast"]);
    // Two colors blended: dark at the left, pale at the right.
    expect(kinds(doc(box("#000000", { gradient: { angle: 0, sharp: true, stops: [fixed("#ffffff")] } }), { ...pale, x: 420, w: 250 }))).toEqual(["contrast"]);
    expect(kinds(doc(box("#000000", { gradient: { angle: 0, sharp: true, stops: [fixed("#ffffff")] } }), { ...pale, x: 40, w: 300 }))).toEqual([]);
  });

  it("takes an outline or a strong shadow as help", () => {
    const pale = { color: fixed("#f0f0f0") };
    expect(kinds(doc(text({}, { ...pale, outline: fixed("#000000"), outlineWidth: 3 })))).toEqual([]);
    expect(kinds(doc(text({}, { ...pale, outline: fixed("#eeeeee"), outlineWidth: 3 })))).toEqual(["contrast"]);
    expect(kinds(doc(text({}, { ...pale, shadow: { color: fixed("#000000"), x: 0, y: 2, blur: 6, opacity: 0.8 } })))).toEqual([]);
  });

  it("looks at the pictures behind a text, and says nothing about ones it can not read", () => {
    const pic = baseComponent({ id: "p", kind: "image", imageAssetId: "sky", x: 0, y: 0, w: 750, h: 500, fit: "cover" });
    const pale = text({}, { color: fixed("#ffffff") });
    const t = doc(pic, pale);
    expect(picturesNeeded(t, scout, snap)).toEqual(["sky"]);
    expect(picturesNeeded(doc(pic, text({ y: 700 })), scout, snap)).toEqual([]);
    expect(picturesNeeded(doc(pale, pic), scout, snap)).toEqual([]);
    expect(kinds(t)).toEqual([]);
    expect(kinds(t, scout, { pictures: new Map([["sky", plain(20, 20, 40)]]) })).toEqual([]);
    expect(kinds(t, scout, { pictures: new Map([["sky", plain(230, 230, 230)]]) })).toEqual(["contrast"]);
    // See-through: the white card shows.
    expect(kinds(t, scout, { pictures: new Map([["sky", plain(20, 20, 40, 0)]]) })).toEqual(["contrast"]);
  });

  it("finds text near the edge, also when it is turned", () => {
    expect(kinds(doc(text({ x: 0 }, { align: "center" })))).toEqual([]);
    const at = checkSide(doc(text({ x: 6, padding: 0 }, { align: "start" })), scout, snap, { minPoints: 5 });
    expect(at.map((p) => p.kind)).toEqual(["edge"]);
    expect(at[0].value).toBeCloseTo(0.5, 1);
    // Standing up along the left side.
    expect(kinds(doc(text({ x: -240, y: 500, w: 500, h: 60, padding: 0, rotation: -90 })))).toEqual(["edge"]);
  });

  it("finds boxes with nothing in them", () => {
    const image = scout.values;
    const art = baseComponent({ id: "a", kind: "image", imageField: "art", x: 50, y: 50, w: 200, h: 200 });
    const bare = { ...scout, values: { ...image, art: undefined, text: "" } };
    expect(kinds(doc(art), bare)).toEqual(["empty"]);
    expect(kinds(doc(art), { ...bare, values: { ...image, art: "x" } })).toEqual([]);
    const rules = baseComponent({ id: "r", kind: "text", field: "text", x: 50, y: 300, w: 200, h: 200, fill: fixed("#eeeeee"), stroke: null });
    expect(kinds(doc(rules), bare)).toEqual(["empty"]);
    expect(kinds(doc({ ...rules, fill: null }), bare)).toEqual([]);
    expect(kinds(doc({ ...rules, showWhen: [{ field: "text", op: "notEmpty" }] }), bare)).toEqual([]);
  });

  it("checks versions and back sides, and groups by layer with the worst first", () => {
    const card: Card = { ...scout, values: { ...scout.values, [CARD_VERSIONS_KEY]: [{ id: "f", name: "Full art", values: {} }], [CARD_BACK_KEY]: { mode: "info", values: {} } } };
    const { sides, without } = sidesOf([card, { ...scout, id: "none", templateId: null, cardTypeId: "gone" }], snap);
    expect(sides.map((s) => s.side)).toEqual([undefined, "Full art", "back side"]);
    expect(without.map((c) => c.id)).toEqual(["none"]);
    const c = text();
    const list = group([
      { side: { ...sides[0], cardName: "A" }, problems: [{ kind: "small", component: c, value: 4 }] },
      { side: { ...sides[1], cardName: "B" }, problems: [{ kind: "small", component: c, value: 3 }, { kind: "cut", component: c }] },
    ]);
    expect(list.map((f) => [f.kind, f.cards.map((x) => x.cardName)])).toEqual([["cut", ["B"]], ["small", ["B", "A"]]]);
  });

  it("finds nothing to read badly in the demo game", () => {
    const found = group(sidesOf(cards, snap).sides.map((side) => ({ side, problems: checkSide(side.data, side.card, snap, { minPoints: 4 }) })));
    expect(found.filter((f) => f.kind !== "empty").map((f) => `${f.kind} ${f.layer}`)).toEqual([]);
  });
});

describe("the checker's screen", () => {
  beforeEach(() => {
    for (const n of names) mockApi[n] = vi.fn();
    localStorage.clear();
    mockApi.getAppInfo.mockResolvedValue(info);
    mockApi.getConfig.mockResolvedValue(config);
    mockApi.currentProject.mockResolvedValue(projectView);
    mockApi.listAssets.mockResolvedValue([]);
    mockApi.queryCards.mockResolvedValue({ cards, total: cards.length });
    mockApi.listCards.mockResolvedValue(cards);
    mockApi.logFrontendError.mockResolvedValue(undefined);
    const unit = snap.templates.find((t) => t.name === "Unit frame")!;
    const poor = (d: TemplateData): TemplateData => ({ ...d, components: d.components.map((c) => (c.id === "name" ? { ...c, font: { ...c.font, size: 14, minSize: 10 } } : c)) });
    mockApi.getSetup.mockResolvedValue({
      ...snap,
      templates: snap.templates.map((t) => (t.id === unit.id ? { ...t, data: poor(t.data) } : t)),
      templateVersions: snap.templateVersions.map((v) => (v.templateId === unit.id ? { ...v, data: poor(v.data) } : v)),
    });
  });

  it("groups findings by template, keeps what is called fine quiet, and leads to the layer", async () => {
    const user = userEvent.setup();
    window.location.hash = "#/design-check";
    render(<App />);
    expect(await screen.findByRole("heading", { name: "Design checker" })).toBeInTheDocument();
    const panel = await screen.findByRole("region", { name: "Unit frame" });
    const title = within(panel).getByText("Name: very small text");
    expect(within(panel).getByText(/Down to 3\.4 points/)).toBeInTheDocument();
    await user.click(within(panel).getByRole("button", { name: "This is fine: Name: very small text" }));
    expect(title).not.toBeInTheDocument();
    await user.click(screen.getByLabelText("Show 1 called fine"));
    await user.click(await screen.findByRole("button", { name: "Warn again: Name: very small text" }));
    // Another limit is remembered and checked at once.
    await user.selectOptions(screen.getByLabelText("Smallest text size"), "5");
    await waitFor(() => expect(mockApi.listCards.mock.calls.length).toBeGreaterThan(1));
    await user.click(await screen.findByRole("link", { name: "Show Name in the template" }));
    const layers = await screen.findByRole("list", { name: "Layers" });
    await waitFor(() => expect(within(layers).getByRole("button", { name: "Name" })).toHaveAttribute("aria-pressed", "true"));
  });
});
