// Card tools: private notes, where used, saved searches, find and replace,
// and saving many cards as images.
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { CardQuery } from "./api/types";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";
import { effectLibrary } from "./test/effectLibrary";
import { config, info, projectView } from "./test/fixtures";

const mockApi = vi.hoisted(() => Object.fromEntries(["getAppInfo", "getConfig", "currentProject", "listAssets", "getSetup", "queryCards", "listCards", "getCard", "saveCard", "effectLibrary", "generatorBatches", "generatorCardNotes", "writePng", "logFrontendError"].map((k) => [k, vi.fn()])));
const mockStudio = vi.hoisted(() => Object.fromEntries(["readSheet", "importSheet", "cardNotes", "saveCardNotes", "document", "saveDocument", "whereUsed", "findReplace", "board", "saveBoard", "setCardStatus"].map((k) => [k, vi.fn()])));
const mockDialogs = vi.hoisted(() => ({ pickFolder: vi.fn(), pickCardFile: vi.fn() }));
const mockExport = vi.hoisted(() => ({ exportCardsToFolder: vi.fn() }));
vi.mock("./api/client", async (orig) => ({ ...(await orig<typeof import("./api/client")>()), api: mockApi }));
vi.mock("./studio/api", () => ({ studioApi: mockStudio }));
vi.mock("./api/dialogs", () => ({ dialogs: mockDialogs }));
vi.mock("./render/exportPng", async (orig) => ({ ...(await orig<typeof import("./render/exportPng")>()), ...mockExport }));

import { App } from "./App";
import { changedPart } from "./studio/FindReplaceDialog";
import { imagesFor } from "./studio/SaveImagesDialog";
import { guessTargets, targetsFor } from "./studio/sheetColumns";
import { NO_FILTERS, filtersActive, queryFor, readSearches, withSearch } from "./studio/searches";

const snap = demoSnapshot();
const cards = demoCards();
const columns = [
  { id: "idea", name: "Idea" },
  { id: "done", name: "Done" },
];
const scout = cards.find((c) => c.name === "Ember Scout")!;

beforeEach(() => {
  cleanup();
  localStorage.clear();
  [mockApi, mockStudio, mockDialogs, mockExport].forEach((m) => Object.values(m).forEach((f) => f.mockReset()));
  mockApi.getAppInfo.mockResolvedValue(info);
  mockApi.getConfig.mockResolvedValue(config);
  mockApi.currentProject.mockResolvedValue(projectView);
  mockApi.listAssets.mockResolvedValue([]);
  mockApi.getSetup.mockResolvedValue(snap);
  mockApi.generatorBatches.mockResolvedValue([]);
  mockApi.generatorCardNotes.mockResolvedValue(null);
  mockApi.effectLibrary.mockResolvedValue(effectLibrary);
  mockApi.getCard.mockResolvedValue(scout);
  mockApi.listCards.mockResolvedValue(cards);
  mockApi.logFrontendError.mockResolvedValue(undefined);
  mockApi.queryCards.mockImplementation(async (q: CardQuery) => {
    const list = q.ids ? cards.filter((c) => q.ids!.includes(c.id)) : cards;
    return { cards: list, total: list.length };
  });
  mockStudio.cardNotes.mockResolvedValue({});
  mockStudio.board.mockResolvedValue(columns);
  mockStudio.setCardStatus.mockResolvedValue(undefined);
  mockStudio.saveCardNotes.mockImplementation(async (_id: string, n: unknown) => n);
  mockStudio.document.mockResolvedValue(null);
  mockStudio.saveDocument.mockResolvedValue(undefined);
  mockStudio.whereUsed.mockResolvedValue([]);
});

function go(hash: string) {
  window.location.hash = hash;
  render(<App />);
}
const library = async () => {
  go("#/cards");
  await screen.findByRole("table", { name: "Cards" });
};

describe("private card notes", () => {
  it("shows the notes and saves changes on their own", async () => {
    const user = userEvent.setup();
    mockStudio.cardNotes.mockResolvedValue({ [scout.id]: { text: "Too strong?", todos: [{ text: "New art", done: false }] } });
    go(`#/cards/${scout.id}`);
    expect(await screen.findByLabelText("Notes")).toHaveValue("Too strong?");
    await user.click(screen.getByRole("checkbox", { name: "New art" }));
    await waitFor(() => expect(mockStudio.saveCardNotes).toHaveBeenLastCalledWith(scout.id, { text: "Too strong?", todos: [{ text: "New art", done: true }] }));
    // Enter adds a to-do; it does not save the card.
    await user.type(screen.getByLabelText("New to-do"), "Test it{Enter}");
    await waitFor(() => expect(mockStudio.saveCardNotes.mock.lastCall![1].todos).toHaveLength(2));
    expect(mockApi.saveCard).not.toHaveBeenCalled();
  });

  it("saves notes typed just before leaving the card, to that card", async () => {
    go(`#/cards/${scout.id}`);
    const box = await screen.findByLabelText("Notes");
    fireEvent.change(box, { target: { value: "Last words" } });
    cleanup();
    await waitFor(() => expect(mockStudio.saveCardNotes).toHaveBeenCalledWith(scout.id, { text: "Last words", todos: [] }));
  });

  it("marks cards with something to do in the library and filters on it", async () => {
    const user = userEvent.setup();
    mockStudio.cardNotes.mockResolvedValue({ [scout.id]: { text: "", todos: [{ text: "New art", done: false }] } });
    await library();
    expect(await screen.findByText("1 to do")).toBeInTheDocument();
    await user.selectOptions(screen.getByLabelText("Notes"), "todos");
    await waitFor(() => expect(mockApi.queryCards.mock.lastCall![0]).toMatchObject({ openTodos: true }));
  });
});

describe("the status board", () => {
  const board = async () => {
    localStorage.setItem("cards-view", "board");
    go("#/cards");
    return screen.findByRole("region", { name: "Idea" });
  };

  it("shows cards by status and moves them from their menu", async () => {
    const user = userEvent.setup();
    mockStudio.cardNotes.mockResolvedValue({ [scout.id]: { text: "", todos: [], status: "idea" }, [cards[1].id]: { text: "", todos: [], status: "a removed one" } });
    const idea = await board();
    expect(await within(idea).findByText("Ember Scout")).toBeInTheDocument();
    // A status the board does not know counts as none; every card is on the board at once.
    expect(within(screen.getByRole("region", { name: "No status" })).getByText(cards[1].name)).toBeInTheDocument();
    expect(mockApi.queryCards.mock.lastCall![0]).not.toHaveProperty("limit");
    await user.selectOptions(screen.getByLabelText("Status of Ember Scout"), "done");
    expect(mockStudio.setCardStatus).toHaveBeenCalledWith([scout.id], "done");
    expect(await within(screen.getByRole("region", { name: "Done" })).findByText("Ember Scout")).toBeInTheDocument();
    await user.selectOptions(screen.getByLabelText("Status of Ember Scout"), "");
    expect(mockStudio.setCardStatus).toHaveBeenLastCalledWith([scout.id], null);
  });

  it("drags the selected cards together, and a drag does not open the card", async () => {
    const user = userEvent.setup();
    await board();
    const none = screen.getByRole("region", { name: "No status" });
    await user.click(within(none).getByLabelText(`Select ${cards[0].name}`));
    await user.click(within(none).getByLabelText(`Select ${cards[1].name}`));
    const tile = within(none).getByText(cards[0].name).closest("li")!;
    const done = screen.getByRole("region", { name: "Done" });
    document.elementFromPoint = () => done;
    fireEvent.pointerDown(tile, { button: 0, clientX: 5, clientY: 5 });
    fireEvent.pointerMove(window, { clientX: 200, clientY: 40 });
    fireEvent.pointerUp(window, { clientX: 200, clientY: 40 });
    fireEvent.click(within(tile).getByText(cards[0].name));
    expect(mockStudio.setCardStatus).toHaveBeenCalledTimes(1);
    expect([...mockStudio.setCardStatus.mock.lastCall![0]].sort()).toEqual([cards[0].id, cards[1].id].sort());
    expect(mockStudio.setCardStatus.mock.lastCall![1]).toBe("done");
    expect(window.location.hash).toBe("#/cards");
    Reflect.deleteProperty(document, "elementFromPoint");
  });

  it("edits the columns and says which cards lose their status", async () => {
    const user = userEvent.setup();
    mockStudio.cardNotes.mockResolvedValue({ [scout.id]: { text: "", todos: [], status: "idea" } });
    mockStudio.saveBoard.mockImplementation(async (c: unknown) => (mockStudio.board.mockResolvedValue(c), c));
    await board();
    await user.click(screen.getByRole("button", { name: "Edit columns…" }));
    const dialog = screen.getByRole("dialog", { name: "Columns of the status board" });
    await user.click(within(dialog).getByRole("button", { name: "Remove Idea" }));
    expect(dialog).toHaveTextContent('1 card in "Idea" will have no status');
    await user.click(within(dialog).getByRole("button", { name: "Add a column" }));
    await user.type(within(dialog).getByLabelText("Column 2"), "Printed");
    await user.click(within(dialog).getByRole("button", { name: "Save" }));
    expect(mockStudio.saveBoard.mock.lastCall![0].map((c: { name: string }) => c.name)).toEqual(["Done", "Printed"]);
    expect(await screen.findByRole("region", { name: "Printed" })).toBeInTheDocument();
  });

  it("filters by status and sets it in the card editor", async () => {
    const user = userEvent.setup();
    expect(queryFor({ ...NO_FILTERS, status: "-" })).toMatchObject({ status: "" });
    expect(queryFor({ ...NO_FILTERS, status: "done" })).toMatchObject({ status: "done" });
    expect(queryFor(NO_FILTERS)).not.toHaveProperty("status");
    go(`#/cards/${scout.id}`);
    await user.selectOptions(await screen.findByLabelText("Status"), "done");
    expect(mockStudio.setCardStatus).toHaveBeenCalledWith([scout.id], "done");
  });
});

describe("where a card is used", () => {
  it("lists decks, packs and abilities with links", async () => {
    mockStudio.whereUsed.mockResolvedValue([
      { kind: "deck", id: "d1", name: "Burn", detail: "3 copies" },
      { kind: "pack", id: "p1", name: "Starter", detail: "in the pack's cards" },
      { kind: "card", id: "c9", name: "Summoner", detail: "names this card" },
    ]);
    go(`#/cards/${scout.id}`);
    const list = await screen.findByLabelText("Where this card is used");
    expect(within(list).getByRole("link", { name: "Burn", hidden: true })).toHaveAttribute("href", "#/decks/d1");
    expect(within(list).getByRole("link", { name: "Summoner", hidden: true })).toHaveAttribute("href", "#/cards/c9");
    expect(list).toHaveTextContent("3 copies");
  });
});

describe("saved searches", () => {
  it("combines several field filters and ignores unfinished ones", () => {
    const q = queryFor({ ...NO_FILTERS, fields: [{ field: "attack", op: "atLeast", value: "2" }, { field: "text", op: "isEmpty", value: "" }, { field: "", op: "equals", value: "x" }, { field: "health", op: "atMost", value: " " }] });
    expect(q.fieldFilters).toEqual([
      { field: "attack", op: "atLeast", value: 2 },
      { field: "text", op: "isEmpty", value: undefined },
    ]);
    expect(filtersActive({ ...NO_FILTERS, fields: [{ field: "", op: "equals", value: "" }] })).toBe(false);
  });

  it("reads damaged data safely and replaces a search with the same name", () => {
    expect(readSearches("junk")).toEqual([]);
    const [a] = readSearches([{ id: "1", name: "Old", filters: { search: "x", descending: "yes", fields: [null, { field: "a", op: "equals", value: "1" }] } }, { id: 2 }]);
    expect(a.filters).toEqual({ ...NO_FILTERS, search: "x", fields: [{ field: "a", op: "equals", value: "1" }] });
    const list = withSearch([a], " old ", NO_FILTERS, "2");
    expect(list).toEqual([{ id: "1", name: "old", filters: NO_FILTERS }]);
  });

  it("saves the current filters under a name and brings them back", async () => {
    const user = userEvent.setup();
    await library();
    await user.click(screen.getByRole("button", { name: /Saved searches/ }));
    expect(screen.getByRole("menuitem", { name: "Save this search…" })).toBeDisabled();
    await user.keyboard("{Escape}");
    await user.type(screen.getByLabelText("Search"), "fire");
    await user.click(screen.getByRole("button", { name: /Saved searches/ }));
    await user.click(screen.getByRole("menuitem", { name: "Save this search…" }));
    const dialog = screen.getByRole("dialog", { name: "Save this search" });
    await user.type(within(dialog).getByLabelText("Name"), "Fire cards");
    await user.click(within(dialog).getByRole("button", { name: "Save" }));
    await waitFor(() => expect(mockStudio.saveDocument).toHaveBeenCalledWith("saved_searches", [expect.objectContaining({ name: "Fire cards", filters: { ...NO_FILTERS, search: "fire" } })]));
    await user.click(screen.getByRole("button", { name: "Clear filters" }));
    expect(screen.getByLabelText("Search")).toHaveValue("");
    await user.click(await screen.findByRole("button", { name: /Saved searches/ }));
    await user.click(screen.getByRole("menuitem", { name: "Fire cards" }));
    expect(screen.getByLabelText("Search")).toHaveValue("fire");
  });
});

describe("find and replace", () => {
  it("cuts a change down to the part that differs", () => {
    expect(changedPart("Deal 2 damage", "Deal 3 damage")).toEqual({ lead: "Deal ", from: "2", to: "3", tail: " damage" });
    expect(changedPart("aa", "aaa")).toEqual({ lead: "", from: "aa", to: "aaa", tail: "" });
    expect(changedPart("The Ember Scout", "The Cinder Scout")).toEqual({ lead: "The ", from: "Ember", to: "Cinder", tail: " Scout" });
    expect(changedPart("fire ball", "fire, ball")).toEqual({ lead: "fire", from: "", to: ",", tail: " ball" });
    expect(changedPart(`${"x".repeat(50)} a`, `${"x".repeat(50)} b`).lead).toHaveLength(31);
  });

  it("lists the matches and changes only the ticked ones", async () => {
    const user = userEvent.setup();
    const change = (cardId: string, cardName: string) => ({ cardId, cardName, place: "field:text", label: "Text", before: "burn", after: "scorch" });
    mockStudio.findReplace.mockResolvedValue({ changes: [change("a", "One"), change("b", "Two")], cards: 2, problems: [] });
    await library();
    await user.click(screen.getByRole("button", { name: "Find and replace…" }));
    const dialog = screen.getByRole("dialog", { name: "Find and replace" });
    expect(within(dialog).getByRole("button", { name: "Replace" })).toBeDisabled();
    await user.type(within(dialog).getByLabelText("Find"), "burn");
    await user.type(within(dialog).getByLabelText("Replace with"), "scorch{Enter}");
    expect(await within(dialog).findByRole("table", { name: "Changes" })).toHaveTextContent("burnscorch");
    expect(mockStudio.findReplace).toHaveBeenLastCalledWith(expect.objectContaining({ find: "burn", replace: "scorch", ids: [] }), null, false);
    await user.click(within(dialog).getByLabelText("Change Two: Text"));
    mockStudio.findReplace.mockResolvedValue({ changes: [change("a", "One")], cards: 1, problems: [] });
    await user.click(within(dialog).getByRole("button", { name: "Replace on 1 card" }));
    await waitFor(() => expect(mockStudio.findReplace).toHaveBeenLastCalledWith(expect.anything(), [{ cardId: "a", place: "field:text" }], true));
    expect(await screen.findByText("Changed 1 card.")).toBeInTheDocument();
  });
});

describe("saving many cards as images", () => {
  it("draws fronts and named back sides, and lists cards without a template", () => {
    const two = { ...scout, values: { ...scout.values, $back: { mode: "info", values: {} } } };
    const plain = { ...scout, id: "p", name: "Plain", cardTypeId: "nope", templateId: null };
    const r = imagesFor([two, plain], snap, true);
    expect(r.items.map((i) => i.card.name)).toEqual(["Ember Scout", "Ember Scout (back)"]);
    expect(r.skipped).toEqual(["Plain"]);
    expect(imagesFor([two], snap, false).items).toHaveLength(1);
  });

  it("saves the selected cards into a folder", async () => {
    const user = userEvent.setup();
    mockDialogs.pickFolder.mockResolvedValue("C:\\out");
    mockExport.exportCardsToFolder.mockResolvedValue({ written: ["a"], failed: [] });
    await library();
    await user.click(screen.getByLabelText("Select Ember Scout"));
    await user.click(within(screen.getByRole("toolbar", { name: "Selected cards" })).getByRole("button", { name: "Save images…" }));
    const dialog = screen.getByRole("dialog", { name: "Save cards as images" });
    expect(within(dialog).getByLabelText("Selected cards (1)")).toBeChecked();
    await user.selectOptions(within(dialog).getByLabelText("Size"), "0.5");
    await user.click(within(dialog).getByRole("button", { name: "Save images…" }));
    expect(await screen.findByText("Saved 1 image in C:\\out.")).toBeInTheDocument();
    const [items, , folder, opts] = mockExport.exportCardsToFolder.mock.lastCall!;
    expect(items).toHaveLength(1);
    expect(folder).toBe("C:\\out");
    expect(opts.scale).toBe(0.5);
  });
});

describe("importing a spreadsheet", () => {
  const unit = snap.cardTypes.find((t) => t.name === "Unit")!;
  const sheet = {
    sheets: ["Notes", "Cards"],
    sheet: 0,
    headerRow: 1,
    headers: ["Title", "Atk", "HP", "Colour", "Thoughts"],
    sample: [["Lava Hound", "3", "2", "Fire", "fun"]],
    rows: 2,
  };
  const report = (over: object) => ({ format: "sheet", total: 2, added: 1, replaced: 1, skipped: [], problems: [], warnings: [], committed: false, ...over });
  const open = async () => {
    const user = userEvent.setup();
    mockDialogs.pickCardFile.mockResolvedValue("C:/ideas.xlsx");
    mockStudio.readSheet.mockResolvedValue(sheet);
    mockStudio.importSheet.mockResolvedValue(report({}));
    await library();
    await user.click(screen.getByRole("button", { name: "Import…" }));
    await user.click(await screen.findByRole("button", { name: "Choose file…" }));
    const dialog = await screen.findByRole("dialog", { name: "Import a spreadsheet" });
    return { user, dialog };
  };

  it("guesses what the columns are, each once", () => {
    const t = targetsFor(snap, null, true);
    expect(guessTargets(["Title", "Kind", "ATK", "Hit points", "Colour", "Rules text", "Rarity", "", "Thoughts"], t)).toEqual(["name", "type", "field:attack", "field:health", "field:element", "field:text", "field:rarity", null, null]);
    expect(guessTargets(["Name", "Title"], t)).toEqual(["name", null]);
    expect(targetsFor(snap, unit.id, false).filter((x) => x.value.startsWith("field:"))).toHaveLength(unit.data.fields.length);
  });

  it("previews with the guessed columns, follows changes and imports", async () => {
    const { user, dialog } = await open();
    expect(within(dialog).getByLabelText("Title becomes")).toHaveValue("name");
    expect(within(dialog).getByLabelText("Thoughts becomes")).toHaveValue("");
    await within(dialog).findByText(/will be added/);
    await user.selectOptions(within(dialog).getByLabelText("Card type"), unit.id);
    // Taking the name column away stops the import.
    await user.selectOptions(within(dialog).getByLabelText("Title becomes"), "");
    expect(within(dialog).getByText("Choose the column with the card names.")).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Nothing to import" })).toBeDisabled();
    await user.selectOptions(within(dialog).getByLabelText("Title becomes"), "name");
    // A target moves; it is never on two columns.
    await user.selectOptions(within(dialog).getByLabelText("Thoughts becomes"), "field:attack");
    expect(within(dialog).getByLabelText("Atk becomes")).toHaveValue("");
    await user.selectOptions(within(dialog).getByLabelText("Cards already in the project"), "update");
    await user.click(await within(dialog).findByRole("button", { name: "Import 2 cards" }));
    const options = {
      sheet: 0,
      headerRow: 1,
      columns: [
        { column: 0, target: "name" },
        { column: 2, target: "field:health" },
        { column: 3, target: "field:element" },
        { column: 4, target: "field:attack" },
      ],
      cardTypeId: unit.id,
      existing: "update",
      commit: true,
    };
    await waitFor(() => expect(mockStudio.importSheet).toHaveBeenLastCalledWith("C:/ideas.xlsx", options, true));
    expect(await screen.findByText("Imported 1 cards, changed 1.")).toBeInTheDocument();
    expect(mockStudio.saveDocument).toHaveBeenCalledWith("sheet-import", expect.objectContaining({ headers: sheet.headers, existing: "update" }));
  });

  it("uses last time's choices for the same headings and reads another sheet", async () => {
    mockStudio.document.mockResolvedValue({ headers: sheet.headers, targets: ["name", null, null, null, "field:gone"], cardTypeId: unit.id, existing: "add" });
    const { user, dialog } = await open();
    await waitFor(() => expect(within(dialog).getByLabelText("Cards already in the project")).toHaveValue("add"));
    expect(within(dialog).getByLabelText("Atk becomes")).toHaveValue("");
    expect(within(dialog).getByLabelText("Thoughts becomes")).toHaveValue("");
    mockStudio.readSheet.mockResolvedValue({ ...sheet, sheet: 1, headers: ["Name", "Attack"], sample: [["A", "1"]] });
    await user.selectOptions(within(dialog).getByLabelText("Sheet"), "1");
    expect(await within(dialog).findByLabelText("Attack becomes")).toHaveValue("field:attack");
    expect(mockStudio.readSheet).toHaveBeenLastCalledWith("C:/ideas.xlsx", 1, null);
  });
});
