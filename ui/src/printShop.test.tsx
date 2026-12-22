import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import type { Card } from "./api/types";
import { PrintSheetDialog } from "./components/PrintSheetDialog";
import { fromDataUrl, toBase64, writePdf } from "./render/pdf";
import { deckPrintList } from "./render/printSheet";
import { backFor, behind, cutMarks, DEFAULT_SHOP, layoutShop, sheetPages, type ShopOptions } from "./render/printShop";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";

const snap = demoSnapshot();
const cards = demoCards();
const byId = new Map(cards.map((c) => [c.id, c]));
const ember = cards.find((c) => c.name === "Ember Scout")!;
const poker = { w: 63.5, h: 88.9 };
const many = (n: number, s = poker) => Array.from({ length: n }, () => s);

describe("print-shop sheets", () => {
  it("lays cards out with their bleeds touching, centered, on the way round that fits more", () => {
    const l = layoutShop(many(9), "letter", 3);
    expect([l.w > l.h, l.pages.map((p) => p.length)]).toEqual([true, [6, 3]]);
    const [a, b] = l.pages[0];
    expect(b.x - a.x).toBeCloseTo(63.5 + 6);
    const last = l.pages[0][5];
    expect(a.x - 3).toBeCloseTo(l.w - (last.x + last.w + 3));
    expect(a.y - 3).toBeCloseTo(l.h - (last.y + last.h + 3));
    expect(layoutShop(many(9), "letter", 0).pages).toHaveLength(1);
    expect(layoutShop([{ w: 500, h: 500 }, poker], "a4", 3).tooBig).toEqual([0]);
    // A tall card joins a row only where the page has room for it.
    const mixed = layoutShop([...many(8), { w: 63.5, h: 120 }, ...many(4)], "a4", 3);
    for (const p of mixed.pages) for (const r of p) expect(r.y + r.h + 3).toBeLessThanOrEqual(mixed.h - 3.9);
    expect(mixed.pages.flat()).toHaveLength(13);
  });

  it("puts each back behind its front, whichever edge the paper turns on", () => {
    const front = { x: 20, y: 30, w: 63.5, h: 88.9 };
    expect(behind(front, 210, 297, "long")).toEqual({ ...front, x: 210 - 20 - 63.5, upsideDown: false });
    expect(behind(front, 210, 297, "short")).toEqual({ ...front, y: 297 - 30 - 88.9, upsideDown: true });
    expect(behind(front, 297, 210, "long")).toEqual({ ...front, y: 210 - 30 - 88.9, upsideDown: true });
    expect(behind(front, 297, 210, "short").upsideDown).toBe(false);
  });

  it("draws cut marks around the block, never over a card or its bleed", () => {
    const l = layoutShop(many(6), "a4", 3);
    const page = l.pages[0];
    const marks = cutMarks(page, l.w, l.h, 3);
    expect(marks.length).toBeGreaterThanOrEqual(8);
    for (const m of marks)
      for (const r of page) {
        const over = Math.max(m.x1, m.x2) > r.x - 2.9 && Math.min(m.x1, m.x2) < r.x + r.w + 2.9 && Math.max(m.y1, m.y2) > r.y - 2.9 && Math.min(m.y1, m.y2) < r.y + r.h + 2.9;
        expect(over).toBe(false);
      }
  });

  it("follows every sheet of fronts with its backs, a double-sided card with its own", () => {
    const two: Card = { ...ember, id: "two", values: { ...ember.values, $back: { name: "Night Ember", values: {} } } };
    const { items } = deckPrintList([{ cardId: ember.id, count: 2 }, { cardId: "two", count: 1 }], null, new Map([...byId, ["two", two]]), snap);
    expect(backFor(items[2], snap)).toMatchObject({ key: "back two", side: { card: { name: "Night Ember" } } });
    expect(backFor(items[0], snap).side).toBeNull();
    const o: ShopOptions = { ...DEFAULT_SHOP, paper: "a4" };
    const pages = sheetPages(layoutShop(many(3), "a4", 3), items, snap, o);
    expect(pages).toHaveLength(2);
    expect(pages[1].images.map((i) => i.image)).toEqual(["back 750x1050", "back 750x1050", "back two"]);
    expect(sheetPages(layoutShop(many(3), "a4", 3), items, snap, { ...o, backs: false })).toHaveLength(1);
  });
});

describe("the PDF writer", () => {
  it("writes a file whose table points at every object, with the cut in the boxes", () => {
    const jpeg = new Uint8Array([0xff, 0xd8, 0xff, 0x00, 0x99]);
    const bytes = writePdf("Déck", new Map([["a", { data: jpeg, width: 1, height: 1 }]]), [
      { width: 100, height: 200, trim: { x: 10, y: 20, w: 50, h: 60 }, images: [{ image: "a", x: 0, y: 0, w: 100, h: 200 }] },
      { width: 100, height: 200, images: [{ image: "a", x: 0, y: 0, w: 10, h: 20, upsideDown: true }], lines: [{ x1: 0, y1: 0, x2: 5, y2: 0 }] },
    ]);
    const text = String.fromCharCode(...bytes);
    const start = Number(/startxref\n(\d+)/.exec(text)![1]);
    expect(text.slice(start, start + 4)).toBe("xref");
    const offsets = [...text.slice(start).matchAll(/(\d{10}) 00000 n/g)].map((m) => Number(m[1]));
    expect(offsets).toHaveLength(8);
    offsets.forEach((o, i) => expect(text.slice(o).startsWith(`${i + 1} 0 obj`)).toBe(true));
    expect(text).toContain("/TrimBox [10 120 60 180]");
    expect(text).toContain("-10 0 0 -20 10 200 cm");
    expect(text).toContain("/Length 5 >>");
  });

  it("turns bytes to base64 and back", () => {
    const b = Uint8Array.from({ length: 100_001 }, (_, i) => i % 256);
    expect(fromDataUrl(`data:x;base64,${toBase64(b)}`)).toEqual(b);
  });
});

it("is reached from Print sheets in the studio, and says what it will write", async () => {
  const user = userEvent.setup();
  render(<PrintSheetDialog studio deckName="D" entries={[{ cardId: ember.id, count: 7 }]} leaderId={null} cards={byId} snap={snap} onClose={vi.fn()} onDone={vi.fn()} />);
  await user.selectOptions(screen.getByLabelText("Print as"), "shop");
  const dialog = screen.getByRole("dialog", { name: "Print-shop files" });
  await user.selectOptions(within(dialog).getByLabelText("Paper"), "a4");
  expect(within(dialog).getByLabelText("Print summary")).toHaveTextContent("7 cards on 1 sheet (landscape), printed on both sides (2 pages).");
  await user.selectOptions(within(dialog).getByLabelText("As"), "pages");
  expect(within(dialog).getByLabelText("Print summary")).toHaveTextContent("7 cards, 14 pages.");
  await user.selectOptions(within(dialog).getByLabelText("As"), "images");
  expect(within(dialog).getByLabelText("Print summary")).toHaveTextContent("1 different card and their backs.");
});
