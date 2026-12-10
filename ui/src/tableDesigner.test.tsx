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
import { PRESETS, cleanTable, presetLayout, sampleView } from "./table/designModel";
import { freeBox, mirrored } from "./table/TableRenderer";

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

  it("keeps designed parts when cleaning and drops defaults", () => {
    const t = cleanTable({ mode: "free", panel: "right", opponent: "mirror", zones: { hand: { area: "auto", display: "auto", box: { x: 1, y: 2, w: 3, h: 4 }, frame: { hideLabel: false } } }, layers: [], theme: { backgroundFit: "cover" } });
    expect(t).toEqual({ mode: "free", zones: { hand: { box: { x: 1, y: 2, w: 3, h: 4 } } } });
    expect(cleanTable({ mode: "auto" })).toBeUndefined();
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
});
