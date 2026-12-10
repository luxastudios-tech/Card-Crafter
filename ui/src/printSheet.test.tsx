import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { PAGE_MARGIN_MM, PAPERS, defaultPaper, deckPrintList, layoutSheets } from "./render/printSheet";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";

const mockDialogs = vi.hoisted(() => ({ pickFolder: vi.fn() }));
vi.mock("./api/dialogs", () => ({ dialogs: mockDialogs }));

import { PrintSheetDialog } from "./components/PrintSheetDialog";

const standard = { width: 750, height: 1050 };
const mm = (n: number) => Math.round((n * 300) / 25.4);

describe("print sheet layout", () => {
  it("fits nine standard cards on a Letter page, at real size with the gap between them", () => {
    const l = layoutSheets(Array(9).fill(standard), { paper: "letter", gapMm: 2 });
    expect(l.landscape).toBe(false);
    expect(l.pages).toHaveLength(1);
    const page = l.pages[0];
    expect(page).toHaveLength(9);
    const gap = mm(2);
    // Rows of three, spaced by card size plus the gap.
    expect(page[1].x - page[0].x).toBe(750 + gap);
    expect(page[3].y - page[0].y).toBe(1050 + gap);
    expect(page[3].x).toBe(page[0].x);
    // Everything stays inside the printable area, centered across the page.
    const margin = mm(PAGE_MARGIN_MM);
    expect(page[0].y).toBe(margin);
    const left = page[0].x;
    const right = PAPERS.letter.width - (page[2].x + 750);
    expect(Math.abs(left - right)).toBeLessThanOrEqual(1);
    expect(page[8].y + 1050).toBeLessThanOrEqual(PAPERS.letter.height - margin);
  });

  it("goes onto more pages, keeps order and turns the page for landscape cards", () => {
    const l = layoutSheets(Array(20).fill(standard), { paper: "a4", gapMm: 2 });
    expect(l.pages.map((p) => p.length)).toEqual([9, 9, 2]);
    expect(l.pages.flat().map((p) => p.index)).toEqual([...Array(20).keys()]);

    const wide = layoutSheets(Array(9).fill({ width: 1050, height: 750 }), { paper: "letter", gapMm: 2 });
    expect(wide.landscape).toBe(true);
    expect(wide.pages).toHaveLength(1);
  });

  it("leaves out cards larger than the page", () => {
    const l = layoutSheets([standard, { width: 4000, height: 4000 }], { paper: "letter", gapMm: 3 });
    expect(l.tooBig).toEqual([1]);
    expect(l.pages.flat()).toHaveLength(1);
  });

  it("picks Letter for the US and A4 elsewhere", () => {
    expect(defaultPaper("en-US")).toBe("letter");
    expect(defaultPaper("en-GB")).toBe("a4");
    expect(defaultPaper("fr-FR")).toBe("a4");
  });
});

describe("print sheet dialog", () => {
  const snap = demoSnapshot();
  const cards = demoCards();
  const byId = new Map(cards.map((c) => [c.id, c]));
  const ember = cards.find((c) => c.name === "Ember Scout")!;
  const fireball = cards.find((c) => c.name === "Fireball")!;

  beforeEach(() => mockDialogs.pickFolder.mockReset());

  it("prints every copy, the leader first", () => {
    const r = deckPrintList([{ cardId: ember.id, count: 3 }, { cardId: "gone", count: 1 }], fireball.id, byId, snap);
    expect(r.items.map((i) => i.card.name)).toEqual(["Fireball", "Ember Scout", "Ember Scout", "Ember Scout"]);
    expect(r.skipped).toHaveLength(1);
  });

  it("shows how many sheets the deck takes and asks for a folder", async () => {
    const user = userEvent.setup();
    const onClose = vi.fn();
    render(<PrintSheetDialog deckName="Fire" entries={[{ cardId: ember.id, count: 4 }, { cardId: fireball.id, count: 8 }]} leaderId={null} cards={byId} snap={snap} onClose={onClose} onDone={vi.fn()} />);
    const dialog = screen.getByRole("dialog", { name: "Print sheets" });
    expect(within(dialog).getByLabelText("Print summary")).toHaveTextContent("12 cards on 2 sheets.");
    await user.clear(within(dialog).getByLabelText("Gap between cards (mm)"));
    await user.type(within(dialog).getByLabelText("Gap between cards (mm)"), "0");
    mockDialogs.pickFolder.mockResolvedValue(null);
    await user.click(within(dialog).getByRole("button", { name: "Save sheets…" }));
    await waitFor(() => expect(mockDialogs.pickFolder).toHaveBeenCalled());
    await user.click(within(dialog).getByRole("button", { name: "Cancel" }));
    expect(onClose).toHaveBeenCalled();
  });
});
