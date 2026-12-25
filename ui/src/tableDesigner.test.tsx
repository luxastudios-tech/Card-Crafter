import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import demoDecks from "../../crates/cardforge-core/demo/decks.json";
import type { Deck, DeckReport } from "./api/types";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";
import { config, info, projectView } from "./test/fixtures";

const mockApi = vi.hoisted(() => ({
  getAppInfo: vi.fn(),
  getConfig: vi.fn(),
  currentProject: vi.fn(),
  getSetup: vi.fn(),
  listCards: vi.fn(),
  customEffectReport: vi.fn(),
  tableMatchView: vi.fn(),
  listAssets: vi.fn(),
  saveRules: vi.fn(),
  startTableMatch: vi.fn(),
  tableMatchCommand: vi.fn(),
  restartTableMatch: vi.fn(),
  endTableMatch: vi.fn(),
  listDecks: vi.fn(),
  checkDeck: vi.fn(),
  logFrontendError: vi.fn(),
}));
vi.mock("./api/client", async (orig) => {
  const actual = await orig<typeof import("./api/client")>();
  return { ...actual, api: mockApi };
});

import { App } from "./App";
import { PRESETS, cleanTable, presetLayout, sampleView, snapBox } from "./table/designModel";
import { REALMS_PRESETS, isRearranged, realmsPlaces, realmsPreset } from "./table/realmsPlaces";
import { freeBox, mirrored, seatBox } from "./table/TableRenderer";

const snap = demoSnapshot();
const cards = demoCards();

const decks: Deck[] = demoDecks.map((d) => ({ ...d, isDemo: true, createdAt: "", updatedAt: "" }));
const goodReport: DeckReport = { valid: true, size: 15, minSize: 15, maxSize: 40, elements: [], rules: [], problems: [] };


beforeEach(() => {
  Object.values(mockApi).forEach((f) => f.mockReset());
  localStorage.clear();
  mockApi.getAppInfo.mockResolvedValue(info);
  mockApi.getConfig.mockResolvedValue(config);
  mockApi.currentProject.mockResolvedValue(projectView);
  mockApi.getSetup.mockResolvedValue(snap);
  mockApi.listCards.mockResolvedValue(cards);
  mockApi.customEffectReport.mockResolvedValue({ dependencies: [], warnings: [] });
  mockApi.tableMatchView.mockResolvedValue(null);
  mockApi.listAssets.mockResolvedValue([]);
  mockApi.saveRules.mockResolvedValue(undefined);
  mockApi.listDecks.mockResolvedValue(decks);
  mockApi.checkDeck.mockResolvedValue(goodReport);
  mockApi.logFrontendError.mockResolvedValue(undefined);
});

function go() {
  window.location.hash = "#/table-designer";
  render(<App />);
}

describe("table designer model", () => {
  it("places every zone in each preset and keeps the look", () => {
    for (const p of PRESETS) {
      const t = presetLayout(p.id, snap.rules.zones, { cardBackAssetId: "b", theme: { backgroundColor: "#000000" } });
      expect(t.mode).toBe("free");
      expect(t.cardBackAssetId).toBe("b");
      for (const z of snap.rules.zones) {
        const b = t.zones![z.id].box!;
        expect(b.x).toBeGreaterThanOrEqual(0);
        expect(b.x + b.w).toBeLessThanOrEqual(100);
        // The viewer's own zones sit on the bottom half.
        if (!z.shared) expect(b.y).toBeGreaterThanOrEqual(44);
      }
      expect(t.layers![0]).toMatchObject({ id: "playmat", side: "eachPlayer" });
    }
  });

  it("mirrors the other player's zones unless they have their own box", () => {
    const t = presetLayout("classic", snap.rules.zones, undefined);
    const own = t.zones!.field.box!;
    expect(freeBox({ zone: "field", owner: 0 }, t, 0, 1)).toEqual(own);
    expect(freeBox({ zone: "field", owner: 1 }, t, 0, 1)).toEqual(mirrored(own));
    // Seen from the other seat, the boxes swap.
    expect(freeBox({ zone: "field", owner: 1 }, t, 1, 0)).toEqual(own);
    const separate = { ...t, opponent: "own" as const, zones: { ...t.zones, field: { ...t.zones!.field, opponentBox: { x: 1, y: 2, w: 3, h: 4 } } } };
    expect(freeBox({ zone: "field", owner: 1 }, separate, 0, 1)).toEqual({ x: 1, y: 2, w: 3, h: 4 });
  });

  it("seats several opponents side by side on the far half", () => {
    const t = presetLayout("classic", snap.rules.zones, undefined);
    const far = mirrored(t.zones!.field.box!);
    // Two opponents: the far half is split into two seats.
    expect(freeBox({ zone: "field", owner: 1 }, t, 0, [1, 2])).toEqual(seatBox(far, 0, 2));
    expect(freeBox({ zone: "field", owner: 2 }, t, 0, [1, 2])).toEqual(seatBox(far, 1, 2));
    expect(seatBox(far, 1, 2).x).toBeCloseTo(50 + far.x / 2);
    expect(seatBox(far, 1, 2).w).toBeCloseTo(far.w / 2);
    // One opponent: unchanged.
    expect(seatBox(far, 0, 1)).toEqual(far);
    expect(sampleView(snap, cards, 4).players).toHaveLength(4);
  });

  it("keeps designed parts when cleaning and drops defaults", () => {
    const t = cleanTable({ mode: "free", panel: "right", opponent: "mirror", zones: { hand: { area: "auto", display: "auto", box: { x: 1, y: 2, w: 3, h: 4 }, frame: { hideLabel: false } } }, layers: [], theme: { backgroundFit: "cover" } });
    expect(t).toEqual({ mode: "free", zones: { hand: { box: { x: 1, y: 2, w: 3, h: 4 } } } });
    expect(cleanTable({ mode: "auto" })).toBeUndefined();
    // The battle screen's switches are part of the table too.
    expect(cleanTable({ centerPopups: true, coach: true, replays: true })).toEqual({ centerPopups: true, coach: true, replays: true });
  });

  it("keeps a piece's size when it only moves on the grid", () => {
    expect(snapBox({ x: 11, y: 21, w: 13, h: 7 }, 5, true)).toEqual({ x: 10, y: 20, w: 13, h: 7 });
    expect(snapBox({ x: 11, y: 21, w: 13, h: 7 }, 5)).toEqual({ x: 10, y: 20, w: 15, h: 5 });
  });

  it("builds a sample match that hides the other hand", () => {
    const v = sampleView(snap, cards);
    const hands = v.zones.filter((z) => z.role === "hand");
    expect(hands.find((z) => z.owner === 0)!.cards).toHaveLength(5);
    expect(hands.find((z) => z.owner === 1)!.cards).toBeNull();
  });
});

describe("table designer screen", () => {
  it("applies a preset, edits a zone and a text layer, and saves only the table", async () => {
    const user = userEvent.setup();
    go();
    await screen.findByRole("heading", { name: "Table designer" });
    expect(screen.getByText(/uses the automatic layout/)).toBeInTheDocument();
    await user.selectOptions(screen.getByLabelText("Start from a preset"), "classic");
    expect(await screen.findByRole("button", { name: "Select Field (yours)" })).toBeInTheDocument();
    // The canvas draws the sample match through the real table renderer.
    expect(screen.getByLabelText("Field of Player 1")).toBeInTheDocument();
    expect(screen.getByLabelText("Field of Player 2")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Field", pressed: false }));
    const props = screen.getByRole("group", { name: "Zone properties" });
    await user.type(within(props).getByLabelText("Label on the table"), "Arena");
    await user.click(within(props).getByLabelText("Hide the zone's name"));

    await user.click(screen.getByRole("button", { name: "Add text" }));
    const layerProps = screen.getByRole("group", { name: "Layer properties" });
    await user.clear(within(layerProps).getByLabelText("Layer text"));
    await user.type(within(layerProps).getByLabelText("Layer text"), "Coffee Duel");
    expect(document.querySelector(".table-layer-text")).toHaveTextContent("Coffee Duel");
    await user.click(screen.getByRole("button", { name: "Undo" }));
    await user.click(screen.getByRole("button", { name: "Redo" }));

    await user.click(screen.getByRole("button", { name: "Save table" }));
    await waitFor(() => expect(mockApi.saveRules).toHaveBeenCalled());
    const saved = mockApi.saveRules.mock.lastCall![0];
    expect(saved.zones).toEqual(snap.rules.zones);
    expect(saved.table.mode).toBe("free");
    expect(saved.table.zones.field).toMatchObject({ label: "Arena", frame: { hideLabel: true } });
    expect(saved.table.layers.some((l: { kind: string; text?: string }) => l.kind === "text" && l.text === "Coffee Duel")).toBe(true);
  }, 15000); // a long typing flow: about 3 s on CI, over 5 s on a busy Windows runner

  it("moves a zone by dragging its handle", async () => {
    const user = userEvent.setup();
    go();
    await screen.findByRole("heading", { name: "Table designer" });
    await user.selectOptions(screen.getByLabelText("Start from a preset"), "classic");
    const handle = await screen.findByRole("button", { name: "Select Hand (yours)" });
    const stage = handle.closest(".table-stage") as HTMLElement;
    stage.getBoundingClientRect = () => ({ x: 0, y: 0, left: 0, top: 0, width: 1000, height: 500, right: 1000, bottom: 500, toJSON: () => ({}) });
    const before = (await screen.findByRole("button", { name: "Select Hand (yours)" })).style.left;
    fireEvent.pointerDown(handle, { clientX: 100, clientY: 100, pointerId: 1 });
    fireEvent.pointerMove(handle, { clientX: 150, clientY: 100, pointerId: 1 });
    fireEvent.pointerUp(handle, { clientX: 150, clientY: 100, pointerId: 1 });
    await waitFor(() => expect(screen.getByRole("button", { name: "Select Hand (yours)" }).style.left).not.toBe(before));
    // 50px of 1000px is 5% of the table.
    expect(parseFloat(screen.getByRole("button", { name: "Select Hand (yours)" }).style.left) - parseFloat(before)).toBeCloseTo(5, 0);
  });

  it("saves a table look whose colors were cleared", async () => {
    const user = userEvent.setup();
    const box = { x: 0, y: 0, w: 10, h: 10 };
    const table = { mode: "free" as const, theme: { textColor: "" }, zones: { hand: { box, frame: { fill: "" } } }, layers: [{ id: "mat", kind: "shape" as const, fill: "#112233", border: "#445566", box }] };
    mockApi.getSetup.mockResolvedValue({ ...snap, rules: { ...snap.rules, frontEnd: { tableLooks: [{ id: "dusk", name: "Dusk", table }] } } });
    window.location.hash = "#/table-designer?look=dusk";
    render(<App />);
    await user.click(await screen.findByRole("button", { name: "mat" }));
    await user.clear(within(screen.getByRole("group", { name: "Layer properties" })).getAllByRole("textbox").find((x) => (x as HTMLInputElement).value === "#112233")!);
    await user.click(screen.getByRole("button", { name: "Save table" }));
    await waitFor(() => expect(mockApi.saveRules).toHaveBeenCalled());
    // The core refuses "" as a color.
    expect(mockApi.saveRules.mock.lastCall![0].frontEnd.tableLooks[0].table).toEqual({ mode: "free", zones: { hand: { box } }, layers: [{ id: "mat", kind: "shape", border: "#445566", box }] });
  });

  it("selects several pieces with Shift-click, moves them together and lines them up", async () => {
    const user = userEvent.setup();
    go();
    await screen.findByRole("heading", { name: "Table designer" });
    await user.selectOptions(screen.getByLabelText("Start from a preset"), "classic");
    const hand = await screen.findByRole("button", { name: "Select Hand (yours)" });
    const stage = hand.closest(".table-stage") as HTMLElement;
    stage.getBoundingClientRect = () => ({ x: 0, y: 0, left: 0, top: 0, width: 1000, height: 500, right: 1000, bottom: 500, toJSON: () => ({}) });
    fireEvent.pointerDown(hand, { clientX: 10, clientY: 10, pointerId: 1 });
    fireEvent.pointerUp(hand, { clientX: 10, clientY: 10, pointerId: 1 });
    const field = screen.getByRole("button", { name: "Select Field (yours)" });
    fireEvent.pointerDown(field, { clientX: 10, clientY: 10, pointerId: 1, shiftKey: true });
    expect(await screen.findByRole("heading", { name: "2 pieces selected" })).toBeInTheDocument();
    const leftOf = (name: string) => parseFloat(screen.getByRole("button", { name }).style.left);
    const [h0, f0] = [leftOf("Select Hand (yours)"), leftOf("Select Field (yours)")];
    // Dragging one moves both by the same amount.
    const h = screen.getByRole("button", { name: "Select Hand (yours)" });
    fireEvent.pointerDown(h, { clientX: 100, clientY: 100, pointerId: 1 });
    fireEvent.pointerMove(h, { clientX: 120, clientY: 100, pointerId: 1 });
    fireEvent.pointerUp(h, { clientX: 120, clientY: 100, pointerId: 1 });
    await waitFor(() => expect(leftOf("Select Hand (yours)") - h0).toBeCloseTo(2, 0));
    expect(leftOf("Select Field (yours)") - f0).toBeCloseTo(2, 0);
    // At the table's edge they stop together, keeping their distance.
    const apart = leftOf("Select Field (yours)") - leftOf("Select Hand (yours)");
    fireEvent.pointerDown(h, { clientX: 900, clientY: 100, pointerId: 1 });
    fireEvent.pointerMove(h, { clientX: 0, clientY: 100, pointerId: 1 });
    fireEvent.pointerUp(h, { clientX: 0, clientY: 100, pointerId: 1 });
    await waitFor(() => expect(Math.min(leftOf("Select Hand (yours)"), leftOf("Select Field (yours)"))).toBeCloseTo(0));
    expect(leftOf("Select Field (yours)") - leftOf("Select Hand (yours)")).toBeCloseTo(apart);
    await user.click(screen.getByRole("button", { name: "Align left" }));
    await waitFor(() => expect(leftOf("Select Hand (yours)")).toBeCloseTo(leftOf("Select Field (yours)")));
  });

  it("selects every piece a box dragged over empty space touches", async () => {
    const user = userEvent.setup();
    go();
    await screen.findByRole("heading", { name: "Table designer" });
    await user.selectOptions(screen.getByLabelText("Start from a preset"), "classic");
    const hand = await screen.findByRole("button", { name: "Select Hand (yours)" });
    const stage = hand.closest(".table-stage") as HTMLElement;
    stage.getBoundingClientRect = () => ({ x: 0, y: 0, left: 0, top: 0, width: 1000, height: 500, right: 1000, bottom: 500, toJSON: () => ({}) });
    const overlay = stage.querySelector(".designer-overlay") as HTMLElement;
    // Drag across the whole stage: everything is selected.
    fireEvent.pointerDown(overlay, { clientX: 0, clientY: 0, pointerId: 2 });
    fireEvent.pointerMove(overlay, { clientX: 1000, clientY: 500, pointerId: 2 });
    expect(stage.querySelector(".designer-marquee")).not.toBeNull();
    fireEvent.pointerUp(overlay, { clientX: 1000, clientY: 500, pointerId: 2 });
    const all = overlay.querySelectorAll(".designer-handle").length;
    expect(await screen.findByRole("heading", { name: `${all} pieces selected` })).toBeInTheDocument();
    expect(stage.querySelector(".designer-marquee")).toBeNull();
    // A plain click on empty space clears it.
    fireEvent.pointerDown(overlay, { clientX: 5, clientY: 5, pointerId: 2 });
    fireEvent.pointerUp(overlay, { clientX: 5, clientY: 5, pointerId: 2 });
    await waitFor(() => expect(screen.queryByRole("heading", { name: /pieces selected/ })).toBeNull());
  });

  it("previews three and four player seats", async () => {
    const user = userEvent.setup();
    go();
    await screen.findByRole("heading", { name: "Table designer" });
    await user.selectOptions(screen.getByLabelText("Start from a preset"), "classic");
    await user.selectOptions(screen.getByLabelText("Preview players"), "4");
    expect(await screen.findByRole("group", { name: "Player 4's side" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Select Hand (yours)" })).toBeNull();
  });
});

describe("the Realms table in the designer", () => {
  const realms = (table: object = {}) => ({ ...snap, rules: { ...snap.rules, table: { mode: "realms" as const, ...table } } });
  const open = async (table: object = {}) => {
    mockApi.getSetup.mockResolvedValue(realms(table));
    go();
    await screen.findByRole("heading", { name: "Table designer" });
    const stage = document.querySelector(".rt-stage.over") as HTMLElement;
    stage.getBoundingClientRect = () => ({ x: 0, y: 0, left: 0, top: 0, width: 1000, height: 500, right: 1000, bottom: 500, toJSON: () => ({}) });
    return userEvent.setup();
  };
  const drag = (name: string, dx: number, dy: number) => {
    const h = screen.getByRole("button", { name });
    fireEvent.pointerDown(h, { clientX: 100, clientY: 100, pointerId: 1 });
    fireEvent.pointerMove(h, { clientX: 100 + dx, clientY: 100 + dy, pointerId: 1 });
    fireEvent.pointerUp(h, { clientX: 100 + dx, clientY: 100 + dy, pointerId: 1 });
  };
  const saved = async (user: ReturnType<typeof userEvent.setup>) => {
    await user.click(screen.getByRole("button", { name: "Save table" }));
    await waitFor(() => expect(mockApi.saveRules).toHaveBeenCalled());
    return mockApi.saveRules.mock.lastCall![0].table;
  };

  it("keeps every piece on the screen, in its usual place and in every preset", () => {
    const view = sampleView(snap, cards);
    for (const p of REALMS_PRESETS) {
      const t = realmsPreset(p.id, view, { mode: "realms" });
      expect(isRearranged(t)).toBe(p.id !== "usual");
      const at = realmsPlaces(view, 0, t);
      expect(at.zones).toHaveLength(view.zones.length);
      for (const b of [...at.zones.map((z) => z.box), ...Object.values(at.parts)]) {
        expect(Math.min(b.x, b.y)).toBeGreaterThanOrEqual(0);
        expect(Math.max(b.x + b.w, b.y + b.h)).toBeLessThanOrEqual(100.05);
      }
    }
  });

  it("gives each player their own boxes, whichever side they sit on", () => {
    const view = sampleView(snap, cards);
    const [box, opponentBox] = [{ x: 1, y: 60, w: 30, h: 20 }, { x: 5, y: 10, w: 30, h: 20 }];
    const t = { mode: "realms" as const, realms: { zones: { field: { box, opponentBox } } } };
    for (const seat of [0, 1]) {
      const field = realmsPlaces(view, seat, t).zones.filter((p) => p.z.zone === "field");
      expect(field.find((p) => p.z.owner === seat)!.box).toEqual(box);
      expect(field.find((p) => p.z.owner !== seat)!.box).toEqual(opponentBox);
    }
  });

  it("moves a zone and the big button, and saves only those", async () => {
    const user = await open();
    drag("Select Field (yours)", 50, 0);
    drag("Select Turn and buttons", -100, 0);
    // Drawn where they were put, by the table itself.
    await waitFor(() => expect(document.querySelectorAll(".rt-place").length).toBeGreaterThan(5));
    const table = await saved(user);
    expect(table.mode).toBe("realms");
    expect(Object.keys(table.realms.zones)).toEqual(["field"]);
    expect(Object.keys(table.realms.zones.field)).toEqual(["box"]);
    expect(Object.keys(table.realms.parts)).toEqual(["actions"]);
  });

  it("puts the other side in the same place, and a piece back where it was", async () => {
    const user = await open({ realms: { zones: { field: { box: { x: 10, y: 55, w: 50, h: 20 } } } } });
    await user.click(screen.getByRole("button", { name: "Field (yours)" }));
    await user.click(screen.getByRole("button", { name: "Same place on the other side" }));
    await user.click(screen.getByRole("button", { name: "Back to its usual place" }));
    const table = await saved(user);
    expect(table.realms.zones).toEqual({ field: { opponentBox: { x: 10, y: 25, w: 50, h: 20 } } });
  });

  it("keeps its decorations apart from the designed table's", async () => {
    const layer = { id: "mat", kind: "shape", box: { x: 0, y: 0, w: 10, h: 10 } };
    const user = await open({ layers: [layer] });
    expect(screen.queryByRole("button", { name: "Select mat" })).toBeNull();
    await user.click(screen.getByRole("button", { name: "Add text" }));
    expect(document.querySelector(".rt-stage .table-layer-text")).toHaveTextContent("Title");
    const table = await saved(user);
    expect(table.mode).toBe("realms");
    expect(table.layers).toEqual([layer]);
    expect(table.realms.layers).toHaveLength(1);
  });
});
