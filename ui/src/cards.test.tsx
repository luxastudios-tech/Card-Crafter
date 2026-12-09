import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { config, info, projectView } from "./test/fixtures";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";
import type { Card, CardQuery } from "./api/types";

const mockApi = vi.hoisted(() => ({
  getAppInfo: vi.fn(),
  getConfig: vi.fn(),
  currentProject: vi.fn(),
  listAssets: vi.fn(),
  getSetup: vi.fn(),
  queryCards: vi.fn(),
  getCard: vi.fn(),
  saveCard: vi.fn(),
  duplicateCards: vi.fn(),
  bulkEditCards: vi.fn(),
  trashCards: vi.fn(),
  restoreCards: vi.fn(),
  deleteCardsForever: vi.fn(),
  emptyCardTrash: vi.fn(),
  exportCards: vi.fn(),
  importCards: vi.fn(),
  logFrontendError: vi.fn(),
}));
const mockDialogs = vi.hoisted(() => ({ pickCardFile: vi.fn(), saveCardFile: vi.fn() }));

vi.mock("./api/client", async (orig) => {
  const actual = await orig<typeof import("./api/client")>();
  return { ...actual, api: mockApi };
});
vi.mock("./api/dialogs", () => ({ dialogs: mockDialogs }));

import { App } from "./App";

const snap = demoSnapshot();
const cards = demoCards();
const byName = (n: string) => cards.find((c) => c.name === n)!;
const idOf = (list: { id: string; name: string }[], n: string) => list.find((i) => i.name === n)!.id;

beforeEach(() => {
  Object.values(mockApi).forEach((f) => f.mockReset());
  Object.values(mockDialogs).forEach((f) => f.mockReset());
  localStorage.clear();
  mockApi.getAppInfo.mockResolvedValue(info);
  mockApi.getConfig.mockResolvedValue(config);
  mockApi.currentProject.mockResolvedValue(projectView);
  mockApi.listAssets.mockResolvedValue([]);
  mockApi.getSetup.mockResolvedValue(snap);
  mockApi.queryCards.mockImplementation(async (q: CardQuery) => {
    let list = q.trashed ? [] : [...cards];
    if (q.ids) list = list.filter((c) => q.ids!.includes(c.id));
    return { cards: list, total: list.length };
  });
  mockApi.logFrontendError.mockResolvedValue(undefined);
});

function go(hash: string) {
  window.location.hash = hash;
  render(<App />);
}

describe("card library", () => {
  it("lists cards with type, element, cost and rarity", async () => {
    go("#/cards");
    const table = await screen.findByRole("table", { name: "Cards" });
    const row = within(table).getByText("Ember Scout").closest("tr")!;
    expect(row).toHaveTextContent("Unit");
    expect(row).toHaveTextContent("Fire");
    expect(row).toHaveTextContent("1 Fire");
    expect(row).toHaveTextContent("Common");
    expect(screen.getByText(`1–${cards.length} of ${cards.length}`)).toBeInTheDocument();
  });

  it("sends search, filters and sorting to the core", async () => {
    const user = userEvent.setup();
    go("#/cards");
    await screen.findByRole("table", { name: "Cards" });
    await user.type(screen.getByLabelText("Search"), "fire");
    await user.selectOptions(screen.getByLabelText("Element"), "Water");
    await user.selectOptions(screen.getByLabelText("Field"), "attack");
    await user.type(screen.getByLabelText("Value"), "2");
    await user.selectOptions(screen.getByLabelText("Sort by"), "Attack");
    await user.click(screen.getByRole("button", { name: "Sort ascending" }));
    await waitFor(() => {
      const q: CardQuery = mockApi.queryCards.mock.lastCall![0];
      expect(q.search).toBe("fire");
      expect(q.elementIds).toEqual([idOf(snap.elements, "Water")]);
      expect(q.fieldFilters).toEqual([{ field: "attack", op: "atLeast", value: 2 }]);
      expect(q.sort).toEqual({ by: "field:attack", descending: true });
      expect(q.offset).toBe(0);
    });
  });

  it("switches to the grid view and remembers it", async () => {
    const user = userEvent.setup();
    go("#/cards");
    await screen.findByRole("table", { name: "Cards" });
    await user.click(screen.getByRole("button", { name: "Grid" }));
    expect(screen.getByRole("list", { name: "Cards" })).toHaveTextContent("Tide Warden");
    expect(localStorage.getItem("cards-view")).toBe("grid");
  });

  it("selects cards and duplicates, trashes or bulk edits them", async () => {
    const user = userEvent.setup();
    go("#/cards");
    await screen.findByRole("table", { name: "Cards" });
    await user.click(screen.getByLabelText("Select Fireball"));
    await user.click(screen.getByLabelText("Select Healing Rain"));
    const bar = screen.getByRole("toolbar", { name: "Selected cards" });
    expect(bar).toHaveTextContent("2 selected");

    mockApi.duplicateCards.mockResolvedValue([{ ...byName("Fireball"), id: "c1" }, { ...byName("Healing Rain"), id: "c2" }]);
    await user.click(within(bar).getByRole("button", { name: "Duplicate" }));
    expect(mockApi.duplicateCards).toHaveBeenCalledWith([byName("Fireball").id, byName("Healing Rain").id]);
    expect(await screen.findByText("Duplicated 2 cards.")).toBeInTheDocument();
  });

  it("bulk edits a field on the selected cards", async () => {
    const user = userEvent.setup();
    go("#/cards");
    await screen.findByRole("table", { name: "Cards" });
    await user.click(screen.getByLabelText("Select Fireball"));
    await user.click(screen.getByLabelText("Select Ember Scout"));
    await user.click(screen.getByRole("button", { name: "Edit a field…" }));
    const dialog = await screen.findByRole("dialog");
    await user.selectOptions(within(dialog).getByLabelText("Field"), "rarity");
    await user.selectOptions(within(dialog).getByLabelText("Value"), "Rare");
    mockApi.bulkEditCards.mockResolvedValue({ updated: 2, skipped: [] });
    await user.click(within(dialog).getByRole("button", { name: /Apply to 2 cards/ }));
    expect(mockApi.bulkEditCards).toHaveBeenCalledWith(expect.arrayContaining([byName("Fireball").id]), { field: "rarity", op: "set", value: idOf(snap.rarities, "Rare") });
    expect(await screen.findByText(/Updated 2 cards/)).toBeInTheDocument();
  });

  it("asks before moving selected cards to the trash", async () => {
    const user = userEvent.setup();
    go("#/cards");
    await screen.findByRole("table", { name: "Cards" });
    await user.click(screen.getByLabelText("Select Fireball"));
    await user.click(within(screen.getByRole("toolbar", { name: "Selected cards" })).getByRole("button", { name: "Move to trash" }));
    expect(mockApi.trashCards).not.toHaveBeenCalled();
    mockApi.trashCards.mockResolvedValue(1);
    await user.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Move to trash" }));
    expect(mockApi.trashCards).toHaveBeenCalledWith([byName("Fireball").id]);
  });

  it("previews an import before committing it", async () => {
    const user = userEvent.setup();
    go("#/cards");
    await screen.findByRole("table", { name: "Cards" });
    mockDialogs.pickCardFile.mockResolvedValue("C:/cards.csv");
    mockApi.importCards.mockImplementation(async (_f: string, opts: { commit: boolean }) => ({
      format: "csv",
      total: 3,
      added: 2,
      replaced: 0,
      skipped: [],
      problems: [{ row: 3, name: "Bad", message: "Cost: \"x\" needs a whole number" }],
      warnings: [],
      committed: opts.commit,
    }));
    await user.click(screen.getByRole("button", { name: "Import…" }));
    const dialog = await screen.findByRole("dialog");
    await user.click(within(dialog).getByRole("button", { name: "Choose file…" }));
    expect(await within(dialog).findByText(/needs a whole number/)).toBeInTheDocument();
    expect(mockApi.importCards).toHaveBeenLastCalledWith("C:/cards.csv", { onConflict: "skip", commit: false }, false);
    await user.click(within(dialog).getByRole("button", { name: "Import 2 cards" }));
    expect(mockApi.importCards).toHaveBeenLastCalledWith("C:/cards.csv", { onConflict: "skip", commit: true }, false);
    expect(await screen.findByText(/Imported 2 cards, skipped 1 with problems/)).toBeInTheDocument();
  });

  it("exports the selected cards as CSV", async () => {
    const user = userEvent.setup();
    go("#/cards");
    await screen.findByRole("table", { name: "Cards" });
    await user.click(screen.getByLabelText("Select Iron Blade"));
    await user.click(within(screen.getByRole("toolbar", { name: "Selected cards" })).getByRole("button", { name: "Export…" }));
    const dialog = await screen.findByRole("dialog");
    await user.click(within(dialog).getByLabelText(/CSV spreadsheet/));
    mockDialogs.saveCardFile.mockResolvedValue("C:/out.csv");
    mockApi.exportCards.mockResolvedValue(1);
    await user.click(within(dialog).getByRole("button", { name: "Export…" }));
    expect(mockApi.exportCards).toHaveBeenCalledWith({ ids: [byName("Iron Blade").id] }, "csv", "C:/out.csv");
  });
});

describe("card editor", () => {
  it("builds the form from the card type and saves through the core", async () => {
    const user = userEvent.setup();
    const scout = byName("Ember Scout");
    mockApi.getCard.mockResolvedValue(scout);
    go(`#/cards/${scout.id}`);
    expect(await screen.findByDisplayValue("Ember Scout")).toBeInTheDocument();
    expect(screen.getByLabelText("Attack")).toHaveValue(1);
    expect(screen.getByLabelText("Cost Fire")).toHaveValue(1);
    expect(screen.getByRole("group", { name: "Keywords" })).toBeInTheDocument();
    await user.clear(screen.getByLabelText("Attack"));
    await user.type(screen.getByLabelText("Attack"), "4");
    mockApi.saveCard.mockImplementation(async (c: Card) => ({ ...scout, ...c, parked: {} }));
    await user.click(screen.getByRole("button", { name: "Save" }));
    const sent = mockApi.saveCard.mock.calls[0][0];
    expect(sent.id).toBe(scout.id);
    expect(sent.values.attack).toBe(4);
    expect(await screen.findByText("Saved.")).toBeInTheDocument();
  });

  it("checks required fields as you edit", async () => {
    const user = userEvent.setup();
    const scout = byName("Ember Scout");
    mockApi.getCard.mockResolvedValue(scout);
    go(`#/cards/${scout.id}`);
    await screen.findByDisplayValue("Ember Scout");
    await user.clear(screen.getByLabelText("Attack"));
    expect(screen.getByText("Required")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Save" }));
    expect(screen.getByText("Fix the highlighted fields first.")).toBeInTheDocument();
    expect(mockApi.saveCard).not.toHaveBeenCalled();
  });

  it("explains which values are kept aside when the type changes", async () => {
    const user = userEvent.setup();
    const scout = byName("Ember Scout");
    mockApi.getCard.mockResolvedValue(scout);
    go(`#/cards/${scout.id}`);
    await screen.findByDisplayValue("Ember Scout");
    await user.selectOptions(screen.getByLabelText("Card type"), "Spell");
    expect(screen.getByText(/Spell has no field for: Attack, Health, Keywords/)).toBeInTheDocument();
    expect(screen.queryByLabelText("Attack")).toBeNull();
    expect(screen.getByLabelText("Cost Fire")).toHaveValue(1);
  });

  it("shows parked values with put back and discard", async () => {
    const user = userEvent.setup();
    const scout = byName("Ember Scout");
    const parkedCard: Card = {
      ...scout,
      values: { ...scout.values, attack: undefined },
      parked: { attack: { label: "Attack", value: 7, fromTypeId: scout.cardTypeId, fromTypeName: "Unit", parkedAt: "" } },
    };
    mockApi.getCard.mockResolvedValue(parkedCard);
    go(`#/cards/${scout.id}`);
    await screen.findByText("Kept aside after a type change");
    await user.click(screen.getByRole("button", { name: "Put back into Attack" }));
    expect(screen.getByLabelText("Attack")).toHaveValue(7);
    mockApi.saveCard.mockImplementation(async (c: Card) => ({ ...parkedCard, ...c, parked: {} }));
    await user.click(screen.getByRole("button", { name: "Save" }));
    expect(mockApi.saveCard.mock.calls[0][0].parked).toEqual({});
  });

  it("creates a new card of the chosen type with defaults", async () => {
    const user = userEvent.setup();
    const spell = idOf(snap.cardTypes, "Spell");
    go(`#/cards/new?type=${spell}`);
    expect(await screen.findByRole("heading", { name: "New card" })).toBeInTheDocument();
    expect(screen.getByLabelText("Card type")).toHaveValue(spell);
    expect(screen.getByLabelText("Rarity")).toHaveValue(idOf(snap.rarities, "Common"));
    await user.type(screen.getByLabelText("Name"), "Frost Bolt");
    await user.type(screen.getByLabelText("Cost Any"), "1");
    await user.type(screen.getByLabelText("Cost Water"), "1");
    await user.selectOptions(screen.getByLabelText("Add to Element"), "Water");
    await user.selectOptions(screen.getByLabelText("Add to Element"), "Fire");
    // The first element drives element color; the order can be changed.
    await user.click(screen.getByRole("button", { name: "Move Fire earlier" }));
    await user.type(screen.getByLabelText("Rules text"), "Freeze a Unit. {{ranged} {{Flying}");
    expect(screen.getByText(/Keywords found: Ranged/)).toBeInTheDocument();
    expect(screen.getByText(/Not a keyword: \{Flying\}/)).toBeInTheDocument();
    // The live preview draws the card with the Spell type's default template.
    const preview = screen.getByRole("complementary", { name: "Card preview" });
    expect(within(preview).getByRole("img", { name: "Frost Bolt" })).toBeInTheDocument();
    expect(within(preview).getByLabelText("Template")).toHaveDisplayValue("Card type default (Spell frame)");
    mockApi.saveCard.mockResolvedValue({ ...byName("Fireball"), id: "new-id", name: "Frost Bolt" });
    mockApi.getCard.mockResolvedValue({ ...byName("Fireball"), id: "new-id", name: "Frost Bolt" });
    await user.click(screen.getByRole("button", { name: "Create card" }));
    const sent = mockApi.saveCard.mock.calls[0][0];
    expect(sent).toMatchObject({ id: null, cardTypeId: spell, name: "Frost Bolt", parked: null, templateId: null, layout: {} });
    expect(sent.values.cost).toEqual({ any: 1, [idOf(snap.elements, "Water")]: 1 });
    expect(sent.values.element).toEqual([idOf(snap.elements, "Fire"), idOf(snap.elements, "Water")]);
  });

  it("picks another template and adjusts the card's layout", async () => {
    const user = userEvent.setup();
    const scout = byName("Ember Scout");
    mockApi.getCard.mockResolvedValue(scout);
    go(`#/cards/${scout.id}`);
    const preview = await screen.findByRole("complementary", { name: "Card preview" });
    await user.selectOptions(within(preview).getByLabelText("Template"), "Spell frame");
    await user.click(within(preview).getByText("Adjust this card"));
    await user.click(within(preview).getByLabelText("Hide Rarity gem"));
    await user.type(within(preview).getByLabelText("Text size of Rules text"), "28");
    mockApi.saveCard.mockImplementation(async (c: Card) => ({ ...scout, ...c }));
    await user.click(screen.getByRole("button", { name: "Save" }));
    const sent = mockApi.saveCard.mock.calls[0][0];
    expect(sent.templateId).toBe(idOf(snap.templates, "Spell frame"));
    expect(sent.layout).toEqual({ rarity: { hidden: true }, rules: { fontSize: 28 } });
  });
});

describe("trash", () => {
  it("restores and permanently deletes only after confirmation", async () => {
    const user = userEvent.setup();
    const fb = { ...byName("Fireball"), deletedAt: "2026-12-06T10:00:00Z" };
    mockApi.queryCards.mockResolvedValue({ cards: [fb], total: 1 });
    go("#/cards/trash");
    await screen.findByRole("table", { name: "Trashed cards" });
    await user.click(screen.getByLabelText("Select Fireball"));
    mockApi.restoreCards.mockResolvedValue(1);
    await user.click(screen.getByRole("button", { name: "Restore selected" }));
    expect(mockApi.restoreCards).toHaveBeenCalledWith([fb.id]);
    await user.click(screen.getByRole("button", { name: "Empty trash" }));
    expect(mockApi.emptyCardTrash).not.toHaveBeenCalled();
    mockApi.emptyCardTrash.mockResolvedValue(1);
    await user.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Delete permanently" }));
    expect(mockApi.emptyCardTrash).toHaveBeenCalledWith(true);
  });
});
