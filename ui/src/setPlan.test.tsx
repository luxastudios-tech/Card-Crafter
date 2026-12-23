// The set planner: which cards fill which slots, and its screen.
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Card } from "./api/types";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";
import { effectLibrary } from "./test/effectLibrary";
import { config, info, projectView } from "./test/fixtures";

const mockApi = vi.hoisted(() => Object.fromEntries(["getAppInfo", "getConfig", "currentProject", "listAssets", "getSetup", "listCards", "effectLibrary", "logFrontendError", "saveCard"].map((k) => [k, vi.fn()])));
const mockStudio = vi.hoisted(() => Object.fromEntries(["cardNotes", "document", "saveDocument", "board", "whereUsed"].map((k) => [k, vi.fn()])));
vi.mock("./api/client", async (orig) => ({ ...(await orig<typeof import("./api/client")>()), api: mockApi }));
vi.mock("./studio/api", () => ({ studioApi: mockStudio }));
vi.mock("./api/dialogs", () => ({ dialogs: {} }));

import { App } from "./App";
import { costOf } from "./routes/DeckStats";
import { fillPlan, fits, gridSlots, newPlan, newSlot, planCards, readPlans, slotValues } from "./studio/setPlan";

const snap = demoSnapshot();
const cards = demoCards();
const scout = cards.find((c) => c.name === "Ember Scout")!;
const unit = snap.cardTypes.find((t) => t.id === scout.cardTypeId)!;
const fire = String(scout.values.element);
const rarity = String(scout.values.rarity);
const total = (c: Card) => Object.values(costOf(c, snap.cardTypes.find((t) => t.id === c.cardTypeId)).amounts).reduce((a, b) => a + b, 0);

beforeEach(() => {
  cleanup();
  localStorage.clear();
  [mockApi, mockStudio].forEach((m) => Object.values(m).forEach((f) => f.mockReset()));
  mockApi.getAppInfo.mockResolvedValue(info);
  mockApi.getConfig.mockResolvedValue(config);
  mockApi.currentProject.mockResolvedValue(projectView);
  mockApi.listAssets.mockResolvedValue([]);
  mockApi.getSetup.mockResolvedValue(snap);
  mockApi.listCards.mockResolvedValue(cards);
  mockApi.effectLibrary.mockResolvedValue(effectLibrary);
  mockApi.logFrontendError.mockResolvedValue(undefined);
  mockStudio.cardNotes.mockResolvedValue({});
  mockStudio.board.mockResolvedValue([{ id: "done", name: "Done" }]);
  mockStudio.document.mockResolvedValue(null);
  mockStudio.saveDocument.mockResolvedValue(undefined);
  mockStudio.whereUsed.mockResolvedValue([]);
});

describe("filling a plan", () => {
  const card = (id: string, values: Record<string, unknown> = {}): Card => ({ ...scout, id, name: id, values: { ...scout.values, ...values } });

  it("matches type, element, rarity and total cost", () => {
    const cost = total(scout);
    expect(fits(scout, newSlot(), snap)).toBe(true);
    expect(fits(scout, newSlot({ typeId: unit.id, elementId: fire, rarityId: rarity, costMin: cost, costMax: cost }), snap)).toBe(true);
    expect(fits(scout, newSlot({ costMin: cost + 1 }), snap)).toBe(false);
    expect(fits(scout, newSlot({ costMax: cost - 1 }), snap)).toBe(false);
    expect(fits(scout, newSlot({ elementId: "-" }), snap)).toBe(false);
    expect(fits(card("plain", { element: "" }), newSlot({ elementId: "-" }), snap)).toBe(true);
    expect(fits(scout, newSlot({ elementId: snap.elements.find((e) => e.id !== fire)!.id }), snap)).toBe(false);
  });

  it("moves a card on when only that lets every slot fill", () => {
    // "a" fits both slots and is first in line for the wide one; "b" only fits the wide one.
    const wide = newSlot({ typeId: unit.id });
    const narrow = newSlot({ elementId: fire });
    const a = card("a");
    const b = card("b", { element: "" });
    const fill = fillPlan({ ...newPlan("P"), slots: [wide, narrow] }, [a, b, card("c", { element: "" })], snap);
    expect(fill.slots[narrow.id]).toEqual([a]);
    expect(fill.slots[wide.id]).toEqual([b]);
    expect(fill.extra.map((c) => c.id)).toEqual(["c"]);
    expect([fill.have, fill.want]).toEqual([2, 2]);
  });

  it("stays quick with thousands of cards and hundreds of slots", () => {
    const many = Array.from({ length: 4000 }, (_, i) => card(`c${i}`));
    const slots = Array.from({ length: 300 }, () => newSlot({ want: 5, elementId: fire }));
    const from = performance.now();
    const fill = fillPlan({ ...newPlan("P"), slots }, many, snap);
    expect([fill.have, fill.extra.length]).toEqual([1500, 2500]);
    expect(performance.now() - from).toBeLessThan(3000);
  });

  it("counts only the cards of the plan's status, and reads damaged plans safely", () => {
    const plan = { ...newPlan("P"), status: "done" };
    expect(planCards(plan, cards, snap, { [scout.id]: { text: "", todos: [], status: "done" } })).toEqual([scout]);
    expect(readPlans("junk")).toEqual([]);
    const [p] = readPlans([{ id: "p", name: "P", slots: [null, { id: "s", want: "4", costMin: "x", costMax: 2 }] }, { id: 3 }]);
    expect(p.slots).toEqual([{ id: "s", want: 4, typeId: "", elementId: "", rarityId: "", costMin: null, costMax: 2, note: "" }]);
  });

  it("makes slots for each element and rarity, and a new card's first values", () => {
    const slots = gridSlots(unit.id, [fire, snap.elements[1].id], [{ id: rarity, want: 3 }, { id: "x", want: 0 }]);
    expect(slots.map((s) => [s.elementId, s.rarityId, s.want])).toEqual([[fire, rarity, 3], [snap.elements[1].id, rarity, 3]]);
    const values = slotValues(slots[0], newPlan("P"), unit);
    expect(fits({ ...scout, values }, slots[0], snap)).toBe(true);
  });
});

describe("the set planner screen", () => {
  const go = () => {
    window.location.hash = "#/set-plan";
    render(<App />);
  };

  it("makes a plan, fills it with the cards and saves it", async () => {
    const user = userEvent.setup();
    go();
    await user.click(await screen.findByRole("button", { name: "New plan" }));
    await user.type(within(screen.getByRole("dialog")).getByLabelText("Name"), "First set");
    await user.click(screen.getByRole("button", { name: "Create plan" }));
    await user.click(screen.getByRole("button", { name: "Add a slot" }));
    await user.selectOptions(screen.getByLabelText("Card type of slot 1"), unit.id);
    await user.selectOptions(screen.getByLabelText("Element of slot 1"), fire);
    await user.clear(screen.getByLabelText("Cards in slot 1"));
    await user.type(screen.getByLabelText("Cards in slot 1"), "99");
    const have = cards.filter((c) => fits(c, newSlot({ typeId: unit.id, elementId: fire }), snap)).length;
    await user.click(screen.getByRole("button", { name: `${have} of 99 cards in slot 1` }));
    expect(within(screen.getByRole("list", { name: "Cards filling slot 1" })).getByRole("link", { name: "Ember Scout" })).toHaveAttribute("href", `#/cards/${scout.id}`);
    expect(screen.getByLabelText("Missing")).toHaveTextContent(`${99 - have} ${unit.name}`);
    await waitFor(() => expect(mockStudio.saveDocument.mock.lastCall![1][0]).toMatchObject({ name: "First set", slots: [{ want: 99, typeId: unit.id, elementId: fire }] }), { timeout: 2000 });
    expect(mockStudio.saveDocument.mock.lastCall![0]).toBe("set_plans");
  });

  it("starts a new card with what the slot asks for", async () => {
    const user = userEvent.setup();
    // A Land needs nothing but an element and a rarity.
    const land = snap.cardTypes.find((t) => t.name === "Land")!;
    mockStudio.document.mockResolvedValue([{ id: "p", name: "Set", slots: [{ id: "s", want: 2, typeId: land.id, elementId: fire, rarityId: rarity }] }]);
    go();
    await user.click(await screen.findByRole("button", { name: "Make a card for slot 1" }));
    await user.type(await screen.findByLabelText("Name"), "New one");
    mockApi.saveCard.mockResolvedValue({ ...scout, id: "n" });
    await user.click(screen.getByRole("button", { name: "Create card" }));
    await waitFor(() => expect(mockApi.saveCard).toHaveBeenCalled());
    expect(mockApi.saveCard.mock.lastCall![0]).toMatchObject({ cardTypeId: land.id, values: { element: [fire], rarity } });
  });

  it("adds many slots, and deletes a plan only after asking", async () => {
    const user = userEvent.setup();
    mockStudio.document.mockResolvedValue([{ id: "p", name: "Set", slots: [] }]);
    go();
    await user.click(await screen.findByRole("button", { name: "Add many slots…" }));
    const dialog = screen.getByRole("dialog");
    expect(within(dialog).getByRole("button", { name: "Add slots" })).toBeDisabled();
    await user.type(within(dialog).getByLabelText(snap.rarities[0].name), "2");
    await user.click(within(dialog).getByRole("button", { name: "Add slots" }));
    expect(within(screen.getByRole("table", { name: "Slots" })).getAllByRole("row")).toHaveLength(snap.elements.length + 1);
    await user.click(screen.getByRole("button", { name: "Delete plan…" }));
    expect(screen.getByRole("button", { name: "Add a slot" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Delete plan" }));
    expect(await screen.findByText(/No plans yet/)).toBeInTheDocument();
  });
});
