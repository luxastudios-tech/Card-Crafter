import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import type { Card } from "./api/types";
import { DeckStatsPanel, deckStats } from "./routes/DeckStats";
import { demoSnapshot } from "./test/demoSnapshot";

const snap = demoSnapshot();
const type = (n: string) => snap.cardTypes.find((t) => t.name === n)!.id;
const el = (n: string) => snap.elements.find((e) => e.name === n)!.id;
const card = (id: string, typeName: string, values: Record<string, unknown>): Card => ({
  id,
  cardTypeId: type(typeName),
  name: id,
  isDemo: false,
  values,
  parked: {},
  deletedAt: null,
  createdAt: "",
  updatedAt: "",
  templateId: null,
  templateVersion: null,
  layout: {},
});
const cards = new Map(
  [
    card("imp", "Unit", { cost: { [el("Fire")]: 1 }, element: [el("Fire")] }),
    card("brute", "Unit", { cost: { [el("Fire")]: 1, any: 2 }, element: [el("Fire"), el("Earth")] }),
    card("wave", "Spell", { cost: { [el("Water")]: 2 } }), // element only from its cost
    card("relic", "Equipment", {}), // a cost field left empty: cost 0
    card("giant", "Unit", { cost: { any: 14 } }),
    card("land", "Land", { element: el("Fire") }), // no cost field
  ].map((c) => [c.id, c]),
);
const entries = [
  { cardId: "imp", count: 4 },
  { cardId: "brute", count: 2 },
  { cardId: "wave", count: 3 },
  { cardId: "relic", count: 1 },
  { cardId: "giant", count: 1 },
  { cardId: "land", count: 5 },
  { cardId: "deleted", count: 9 },
];

describe("deck stats", () => {
  it("adds up costs into a curve and spreads elements and card types", () => {
    const s = deckStats(entries, cards, snap);
    expect(s.copies).toBe(16);
    expect(s.costed).toBe(11);
    expect(s.curve.slice(0, 4)).toEqual([1, 4, 3, 2]);
    expect(s.curve[10]).toBe(1); // 14 counts as 10+
    expect(s.average).toBeCloseTo((4 * 1 + 2 * 3 + 3 * 2 + 0 + 14) / 11);
    expect(s.currencies.map((c) => c.name)).toEqual(["Any element", "Fire", "Water"]);
    expect(s.elements.map((e) => [e.name, e.copies])).toEqual([
      ["Fire", 11],
      ["Water", 3],
      ["Earth", 2],
    ]);
    expect(s.noElement).toBe(2);
    expect(s.types.map((t) => [t.name, t.copies])).toEqual([
      ["Unit", 7],
      ["Spell", 3],
      ["Equipment", 1],
      ["Land", 5],
    ]);
    // Only one thing costs are paid in.
    const fire = deckStats(entries, cards, snap, `element:${el("Fire")}`);
    expect(fire.curve.slice(0, 3)).toEqual([5, 6, 0]);
  });

  it("shows the curve, the spreads and a choice of what to count", async () => {
    const user = userEvent.setup();
    render(<DeckStatsPanel entries={entries} cards={cards} snap={snap} />);
    const curve = screen.getByRole("list", { name: "Cost curve" });
    expect(within(curve).getByLabelText("Cost 1: 4")).toBeInTheDocument();
    expect(within(curve).getByLabelText("Cost 10+: 1")).toBeInTheDocument();
    expect(screen.getByText(/5 cards have no cost field and are left out/)).toBeInTheDocument();
    const elements = screen.getByRole("list", { name: "Element spread" });
    expect(within(elements).getByTitle("Fire: 11 of 16 cards (69%)")).toBeInTheDocument();
    expect(within(elements).getByTitle("No element: 2 of 16 cards (13%)")).toBeInTheDocument();
    expect(screen.getByRole("list", { name: "Card type spread" })).toHaveTextContent("Land5 · 31%");
    await user.selectOptions(screen.getByLabelText("Cost curve counts"), "Fire only");
    expect(within(curve).getByLabelText("Cost 0: 5")).toBeInTheDocument();
  });

  it("shows nothing for an empty deck", () => {
    const { container } = render(<DeckStatsPanel entries={[]} cards={cards} snap={snap} />);
    expect(container).toBeEmptyDOMElement();
  });
});
