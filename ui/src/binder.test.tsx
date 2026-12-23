import { fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import type { Card, CardOwnership, SetupSnapshot } from "./api/types";
import { CollectionView } from "./frontend/CollectionView";
import { BinderView } from "./packs/BinderView";
import { DEFAULT_BINDER, binders, filled, pagesOf } from "./packs/binder";
import { cardSetId } from "./packs/model";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";

vi.mock("./frontend/motion", async (orig) => ({ ...(await orig<typeof import("./frontend/motion")>()), motionOn: () => true }));

/** Twelve cards: ten of the set Tide, one in no set, one with a full art. */
function game(): { snap: SetupSnapshot; cards: Card[] } {
  const snap = structuredClone(demoSnapshot());
  const kind = snap.cardTypes[0];
  kind.data.fields = [...kind.data.fields.filter((f) => f.kind !== "cardSet"), { ...kind.data.fields[0], id: "set", kind: "cardSet" }];
  snap.cardSets = [{ ...snap.rarities[0], id: "tide", name: "Tide", data: { color: "#1c7ed6", code: "TD" } }] as unknown as SetupSnapshot["cardSets"];
  snap.rules.packs = { ...snap.rules.packs!, enabled: true, foils: [{ id: "holo", name: "Holo" }] as never };
  const base = demoCards().find((c) => c.cardTypeId === kind.id) ?? { ...demoCards()[0], cardTypeId: kind.id };
  const cards = Array.from({ length: 12 }, (_, i) => ({
    ...base,
    id: `c${i}`,
    name: `Card ${String.fromCharCode(65 + i)}`,
    values: { ...base.values, set: i === 11 ? undefined : "tide", ...(i === 0 ? { $versions: [{ id: "full", name: "Full art" }] } : {}) },
  }));
  return { snap, cards };
}
const own = (id: string, pulled: number, foils: Record<string, number> = {}): CardOwnership => ({ cardId: id, pulled, foils, allowed: pulled });

describe("binder pockets", () => {
  it("has a pocket for every card and version of a set, filled with what is owned", () => {
    const { snap, cards } = game();
    expect(cardSetId(cards[0], snap)).toBe("tide");
    const mine = [own("c0", 1, { "v:full": 1 }), own("c1", 3, { holo: 1 }), own("c2", 0)];
    const [tide, other] = binders(snap, cards, mine, DEFAULT_BINDER);
    expect([tide.name, tide.pockets.length, other.name, other.pockets.length]).toEqual(["Tide", 12, "Other cards", 1]);
    // Only the full art of card A was pulled, so its plain pocket stays empty.
    expect(tide.pockets.slice(0, 4).map((p) => [p.card.id, p.version?.id ?? null, p.owned, p.copies, p.print])).toEqual([
      ["c0", null, false, null, ""],
      ["c0", "full", true, 1, "v:full"],
      ["c1", null, true, 3, "holo"],
      ["c2", null, false, null, ""],
    ]);
    expect(filled(tide)).toBe(2);
    expect(pagesOf(tide, DEFAULT_BINDER).map((p) => p.length)).toEqual([9, 3]);
    // Without pockets for versions, any copy fills the card's pocket.
    const [plain] = binders(snap, cards, mine, { ...DEFAULT_BINDER, versions: false });
    expect([plain.pockets.length, plain.pockets[0].owned]).toEqual([11, true]);
    // A game without locked cards.
    expect(binders(snap, cards, null, DEFAULT_BINDER).every((b) => filled(b) === b.pockets.length)).toBe(true);
  });
});

describe("binders on screen", () => {
  it("opens a binder, turns its pages and enlarges a card", async () => {
    const user = userEvent.setup();
    const { snap, cards } = game();
    const map = new Map(cards.map((c) => [c.id, c]));
    render(<CollectionView snap={snap} cards={map} ownership={[own("c0", 2, { "v:full": 1 }), own("c1", 1)]} options={{ binder: { columns: 2, rows: 2 } }} />);
    await user.click(screen.getByRole("button", { name: "Open Tide, 3 of 12" }));
    const book = screen.getByRole("region", { name: "Tide" });
    expect(within(book).getByText("Pages 1 and 2 of 3")).toBeInTheDocument();
    expect(within(book).getByRole("button", { name: "Card C (missing)" })).toBeInTheDocument();
    await user.click(within(book).getByRole("button", { name: "Pages after" }));
    expect(book.querySelector(".binder-leaf.on")).not.toBeNull();
    expect(await within(book).findByText("Page 3 of 3")).toBeInTheDocument();
    expect(within(book).getByRole("button", { name: "Pages after" })).toBeDisabled();
    fireEvent.keyDown(book, { key: "ArrowLeft" });
    await within(book).findByText("Pages 1 and 2 of 3");
    await user.click(within(book).getByRole("button", { name: "Card A, Full art" }));
    expect(within(screen.getByRole("dialog", { name: "Card A" })).getByRole("button", { name: "Full art" })).toHaveAttribute("aria-pressed", "true");
    await user.click(screen.getByRole("button", { name: "Close" }));
    await user.click(screen.getByRole("button", { name: "All cards" }));
    expect(screen.getByRole("list", { name: "Cards" })).toBeInTheDocument();
  });

  it("can keep missing cards a secret", async () => {
    const { snap, cards } = game();
    render(<BinderView snap={{ ...snap, cardSets: [] }} cards={cards} ownership={[]} options={{ names: false }} onOpen={() => {}} />);
    expect(screen.getByRole("button", { name: "Number 03 (missing)" })).toBeDisabled();
    expect(screen.queryByText(/Card B/)).toBeNull();
  });
});
