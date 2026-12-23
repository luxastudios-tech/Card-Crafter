// The spreadsheet view: clipboard text, filling, columns, and typing,
// checking and saving in the table.
import { cleanup, createEvent, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { CardGrid, GridColumn, GridEdits, GridRow } from "./studio/api";
import { demoSnapshot } from "./test/demoSnapshot";

const mockStudio = vi.hoisted(() => ({ grid: vi.fn(), saveGrid: vi.fn() }));
vi.mock("./studio/api", () => ({ studioApi: mockStudio }));

import { CardSheet } from "./studio/CardSheet";
import { NAME, NO_LOOK, afterSave, fillDown, fromClipboard, moveColumn, pasteAt, readLook, toClipboard, visible, withCells } from "./studio/grid";

const column = (id: string, kind: GridColumn["kind"], more: Partial<GridColumn> = {}): GridColumn => ({ id, label: id[0].toUpperCase() + id.slice(1), kind, required: false, editable: true, options: [], many: false, ...more });
const columns = [column(NAME, null, { label: "Name", required: true }), column("attack", "number"), column("element", "element", { options: ["Fire", "Water"] }), column("abilities", "abilities", { editable: false }), column("text", "longText")];
const row = (id: string, attack: string, element = "Fire"): GridRow => ({ id, cells: { [NAME]: `Card ${id}`, attack, element, abilities: "Roar" }, images: {} });
const rows = ["1", "2", "3", "4"].map((n) => row(n, n));

describe("spreadsheet cells", () => {
  it("copies and pastes like other spreadsheets", () => {
    const cells = [
      ["plain", 'says "hi"', "two\nlines"],
      ["", "tab\there", '"quoted"'],
    ];
    expect(fromClipboard(toClipboard(cells))).toEqual(cells);
    // As Excel writes it: Windows line ends and one more at the end.
    expect(fromClipboard('a\tb\r\n"c\nd"\te\r\n')).toEqual([["a", "b"], ["c\nd", "e"]]);
    expect(fromClipboard('5" tall\t"open')).toEqual([['5" tall', '"open']]);
    expect(fromClipboard("one")).toEqual([["one"]]);
    expect(fromClipboard("a\t")).toEqual([["a", ""]]);
    expect(fromClipboard("")).toEqual([[""]]);
  });

  it("pastes a block, or one cell all over the selection", () => {
    const all = pasteAt([["9"]], { top: 0, bottom: 2, left: 1, right: 1 }, rows, columns);
    expect(all.changes.map((c) => [c.row.id, c.col, c.text])).toEqual([["1", "attack", "9"], ["2", "attack", "9"], ["3", "attack", "9"]]);
    const block = pasteAt([["7", "Water", "x"], ["8", "Fire", "y"], ["9", "Fire", "z"]], { top: 2, bottom: 2, left: 1, right: 1 }, rows, columns);
    expect(block.changes).toHaveLength(4);
    expect(block).toMatchObject({ locked: 2, outside: 3, block: { top: 2, bottom: 3, left: 1, right: 3 } });
  });

  it("fills down, repeating the rows it starts from", () => {
    const edits = withCells({}, [{ row: rows[0], col: "attack", text: "50" }]);
    expect(fillDown(edits, { top: 0, bottom: 1, left: 1, right: 3 }, 9, rows, columns).map((c) => [c.row.id, c.col, c.text])).toEqual([["3", "attack", "50"], ["3", "element", "Fire"], ["4", "attack", "2"], ["4", "element", "Fire"]]);
  });

  it("forgets a cell that is back at what is saved, and keeps what was typed while saving", () => {
    const e = withCells({}, [{ row: rows[0], col: "attack", text: "5" }, { row: rows[1], col: "attack", text: "6" }]);
    expect(e["1"].attack).toEqual({ was: "1", text: "5" });
    expect(withCells(e, [{ row: rows[0], col: "attack", text: "1" }])).toEqual({ "2": { attack: { was: "2", text: "6" } } });
    const typedOn = withCells(e, [{ row: rows[0], col: "attack", text: "55" }]);
    expect(afterSave(typedOn, e, ["1", "2"])).toEqual({ "1": { attack: { was: "5", text: "55" } } });
    expect(afterSave(e, e, ["1"])).toEqual({ "2": e["2"] });
  });

  it("hides and moves columns, with the name always first", () => {
    const ids = (l = NO_LOOK) => visible(columns, l).map((c) => c.id);
    expect(ids({ ...NO_LOOK, hidden: ["attack", NAME] })).toEqual([NAME, "element", "abilities", "text"]);
    const moved = moveColumn(columns, NO_LOOK, "text", "attack");
    expect(ids(moved)).toEqual([NAME, "text", "attack", "element", "abilities"]);
    expect(ids(moveColumn(columns, moved, "text", "abilities"))).toEqual([NAME, "attack", "element", "abilities", "text"]);
    expect(moveColumn(columns, moved, "text", NAME)).toBe(moved);
    // A field added later goes to the end; damaged settings are ignored.
    expect(ids({ ...NO_LOOK, order: ["text", "attack"] })).toEqual([NAME, "text", "attack", "element", "abilities"]);
    expect(readLook("{bad")).toEqual(NO_LOOK);
    expect(readLook('{"order":[1,"a"],"widths":{"a":5,"b":200}}')).toEqual({ order: ["a"], hidden: [], widths: { b: 200 } });
  });
});

describe("CardSheet", () => {
  const snap = demoSnapshot();
  const query = {};
  let saved: GridRow[];
  let project = 0;
  const grid = (): CardGrid => ({ columns, rows: saved });
  const check = async (edits: GridEdits, commit: boolean) => {
    const problems = Object.entries(edits).flatMap(([id, cells]) => (cells.attack && !/^\d*$/.test(cells.attack.text) ? [{ id, column: "attack", message: `"${cells.attack.text}" is not a number` }] : []));
    const fine = Object.keys(edits).filter((id) => !problems.some((p) => p.id === id));
    if (commit) saved = saved.map((r) => (fine.includes(r.id) ? { ...r, cells: { ...r.cells, ...Object.fromEntries(Object.entries(edits[r.id]).map(([c, e]) => [c, e.text])) } } : r));
    return { problems, fine };
  };
  const onOpen = vi.fn();
  function open(readOnly = false, id = `p${++project}`) {
    const View = ({ version }: { version: number }) => <CardSheet projectId={id} snap={snap} query={query} typeId="" version={version} readOnly={readOnly} onOpen={onOpen} onSaved={() => r.rerender(<View version={version + 1} />)} />;
    const r = render(<View version={0} />);
    return { id, user: userEvent.setup() };
  }
  const cell = (r: number, c: number) => document.querySelector<HTMLElement>(`[data-cell="${r}:${c}"]`)!;
  const pick = (r: number, c: number, shiftKey = false) => fireEvent.pointerDown(cell(r, c), { button: 0, shiftKey });
  const ready = () => screen.findByRole("grid", { name: "Cards as a table" });

  beforeEach(() => {
    cleanup();
    localStorage.clear();
    saved = rows;
    onOpen.mockReset();
    mockStudio.grid.mockReset().mockImplementation(async () => grid());
    mockStudio.saveGrid.mockReset().mockImplementation(check);
  });

  it("types over a cell, moves on, and saves only when asked", async () => {
    const { user } = open();
    await ready();
    expect(screen.getByRole("button", { name: "Save changes" })).toBeDisabled();
    pick(0, 1);
    await user.keyboard("12{Enter}7{Tab}");
    expect(cell(0, 1)).toHaveTextContent("12");
    expect(cell(1, 1)).toHaveTextContent("7");
    expect(cell(1, 2)).toHaveClass("active");
    expect(screen.getByRole("status")).toHaveTextContent("2 changed cells on 2 cards");
    expect(mockStudio.saveGrid.mock.calls.every(([, commit]) => !commit)).toBe(true);
    // Esc gives up on a cell.
    await user.keyboard("{F2}zzz{Escape}");
    expect(cell(1, 2)).toHaveTextContent("Fire");
    await user.click(screen.getByRole("button", { name: "Save changes" }));
    expect(await screen.findByText("Saved 2 cards.")).toBeInTheDocument();
    expect(mockStudio.saveGrid).toHaveBeenLastCalledWith({ "1": { attack: { was: "1", text: "12" } }, "2": { attack: { was: "2", text: "7" } } }, true);
    await waitFor(() => expect(cell(0, 1)).not.toHaveClass("changed"));
    expect(cell(0, 1)).toHaveTextContent("12");
  });

  it("marks a bad cell with the reason and still saves the other cards", async () => {
    const { user } = open();
    await ready();
    pick(0, 1);
    await user.keyboard("lots{Enter}8{Enter}");
    await waitFor(() => expect(cell(0, 1)).toHaveClass("bad"));
    expect(cell(0, 1)).toHaveAttribute("title", '"lots" is not a number');
    expect(screen.getByRole("status")).toHaveTextContent("1 card with a problem");
    pick(0, 1);
    expect(screen.getByText('"lots" is not a number')).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Save changes" }));
    expect(await screen.findByText("Saved 1 card. 1 card with a red cell was not saved.")).toBeInTheDocument();
    expect(cell(0, 1)).toHaveTextContent("lots");
    expect(saved[1].cells.attack).toBe("8");
    // Nothing good is left to save.
    await waitFor(() => expect(screen.getByRole("button", { name: "Save changes" })).toBeDisabled());
  });

  it("pastes, fills down, clears, undoes and redoes", async () => {
    const { user } = open();
    await ready();
    pick(0, 1);
    const sink = screen.getByLabelText("Selected cell");
    fireEvent.paste(sink, { clipboardData: { getData: () => "5\tWater\tx\r\n6\tFire\ty\r\n" } });
    expect(cell(1, 1)).toHaveTextContent("6");
    expect(cell(0, 2)).toHaveTextContent("Water");
    expect(screen.getByText(/2 cells can only be changed in the card editor/)).toBeInTheDocument();

    const copied = vi.fn();
    pick(0, 1);
    pick(1, 2, true);
    fireEvent(sink, Object.assign(createEvent.copy(sink), { clipboardData: { setData: copied } }));
    expect(copied).toHaveBeenCalledWith("text/plain", "5\tWater\n6\tFire");

    pick(0, 2);
    pick(3, 2, true);
    await user.keyboard("{Control>}d{/Control}");
    expect([1, 2, 3].map((r) => cell(r, 2).textContent)).toEqual(["Water", "Water", "Water"]);
    await user.keyboard("{Delete}");
    expect(cell(3, 2)).toHaveTextContent("");
    await user.keyboard("{Control>}zz{/Control}");
    expect(cell(3, 2)).toHaveTextContent("Fire");
    await user.keyboard("{Control>}y{/Control}");
    expect(cell(3, 2)).toHaveTextContent("Water");
  });

  it("keeps unsaved cells when the screen is left, until they are discarded", async () => {
    const { user, id } = open();
    await ready();
    pick(0, 1);
    await user.keyboard("12{Enter}");
    cleanup();
    open(false, id);
    await ready();
    expect(cell(0, 1)).toHaveTextContent("12");
    await user.click(screen.getByRole("button", { name: "Discard…" }));
    await user.click(screen.getByRole("button", { name: "Discard" }));
    expect(cell(0, 1)).toHaveTextContent("1");
    expect(screen.getByRole("button", { name: "Save changes" })).toBeDisabled();
  });

  it("opens the card for abilities, and hides columns", async () => {
    const { user } = open();
    await ready();
    await user.click(within(cell(2, 3)).getByRole("button", { name: "Roar" }));
    expect(onOpen).toHaveBeenCalledWith("3");
    await user.click(screen.getByRole("button", { name: "Columns" }));
    await user.click(screen.getByLabelText("Element"));
    await user.click(screen.getByRole("button", { name: "Move Text left" }));
    expect(screen.getAllByRole("columnheader").slice(1).map((h) => h.textContent)).toEqual(["Name *", "Attack", "Text", "Abilities"]);
    expect(screen.getByRole("button", { name: "Columns (1 hidden)" })).toBeInTheDocument();
  });

  it("shows the rows again when there are fewer than it was scrolled to", async () => {
    saved = Array.from({ length: 2000 }, (_, i) => row(String(i), "1"));
    const { user } = open();
    await ready();
    const box = document.querySelector<HTMLElement>(".sheet-box")!;
    box.scrollTop = 60000;
    fireEvent.scroll(box);
    expect(cell(0, 0)).toBeNull();
    expect(cell(1880, 0)).toBeInTheDocument();
    saved = rows;
    pick(1880, 1);
    await user.keyboard("5{Enter}");
    await user.click(screen.getByRole("button", { name: "Save changes" }));
    await waitFor(() => expect(cell(0, 0)).toHaveTextContent("Card 1"));
  });

  it("draws only the rows in view, and changes nothing when read-only", async () => {
    saved = Array.from({ length: 2000 }, (_, i) => row(String(i), "1"));
    const { user } = open(true);
    await ready();
    expect(document.querySelectorAll("[data-cell]").length).toBeLessThan(250);
    pick(0, 1);
    await user.keyboard("9{Enter}{Delete}");
    expect(cell(0, 1)).toHaveTextContent("1");
    expect(mockStudio.saveGrid).not.toHaveBeenCalled();
  });
});
