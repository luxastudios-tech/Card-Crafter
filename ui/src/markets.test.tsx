import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Card, GameRules, MatchCardView, MatchView } from "./api/types";
import { demoSnapshot } from "./test/demoSnapshot";

const mockApi = vi.hoisted(() => ({ effectLibrary: vi.fn(), listCards: vi.fn() }));
vi.mock("./api/client", async (orig) => {
  const actual = await orig<typeof import("./api/client")>();
  return { ...actual, api: mockApi };
});

import { MarketsEditor, marketsSummary } from "./setup/MarketsEditor";
import { BuyCard, looksLike, PriceBadge } from "./table/market";

const snap = demoSnapshot();
const type = snap.cardTypes[0];
const cards = ["Copper", "Silver", "Gold"].map((name) => ({ id: name.toLowerCase(), name, cardTypeId: type.id, values: {} }) as unknown as Card);

beforeEach(() => {
  mockApi.effectLibrary.mockResolvedValue([]);
  mockApi.listCards.mockResolvedValue(cards);
});

function Harness({ onValue }: { onValue: (r: GameRules) => void }) {
  const [rules, setRules] = useState(snap.rules);
  return (
    <MarketsEditor
      rules={rules}
      snap={snap}
      onChange={(patch) => {
        const next = { ...rules, ...patch };
        setRules(next);
        onValue(next);
      }}
    />
  );
}

describe("the markets editor", () => {
  it("adds a market with its own shared zones and fills its common deck", async () => {
    const user = userEvent.setup();
    let rules = snap.rules;
    render(<Harness onValue={(r) => (rules = r)} />);
    await user.click(screen.getByRole("button", { name: "Add a market" }));
    const m = rules.markets![0];
    expect(m).toEqual({ id: "market", name: "Market", row: "market", deck: "market_deck", size: 5, refill: "atOnce", resource: snap.resources[0].id, price: { kind: "cost" }, cards: [] });
    expect(rules.zones.slice(-2)).toMatchObject([
      { id: "market", shared: true, role: "other", visibility: "public" },
      { id: "market_deck", shared: true, role: "other", visibility: "hidden" },
    ]);
    expect(marketsSummary(rules)).toBe("Market");
    const deck = within(screen.getByRole("group", { name: "Common deck of Market" }));
    await user.selectOptions(await deck.findByLabelText("Add a card"), "gold");
    expect(rules.markets![0].cards).toEqual([{ cardId: "gold", count: 3 }]);
    expect(deck.getByText(/fewer cards than the 5 for sale/)).toBeInTheDocument();
    await user.click(deck.getByRole("button", { name: "Add all 2" }));
    expect(rules.markets![0].cards.map((c) => c.cardId)).toEqual(["gold", "copper", "silver"]);
    await user.click(deck.getByRole("button", { name: "Take Copper out" }));
    expect(deck.getByText("Common deck: 4 cards")).toBeInTheDocument();
  });

  it("keeps only the settings that are used", async () => {
    const user = userEvent.setup();
    let rules = snap.rules;
    render(<Harness onValue={(r) => (rules = r)} />);
    await user.click(screen.getByRole("button", { name: "Add a market" }));
    await user.selectOptions(screen.getByLabelText("Empty places are filled"), "turnStarts");
    await user.click(screen.getByLabelText("Then replace all of them"));
    await user.selectOptions(screen.getByLabelText("Price"), "fixed");
    await user.selectOptions(screen.getByLabelText("Place"), "bottom");
    expect(rules.markets![0]).toMatchObject({ refill: "turnStarts", sweep: true, price: { kind: "fixed", amount: 1 }, place: "bottom" });
    await user.selectOptions(screen.getByLabelText("Empty places are filled"), "atOnce");
    await user.selectOptions(screen.getByLabelText("Place"), "top");
    expect(rules.markets![0]).not.toHaveProperty("sweep");
    expect(rules.markets![0]).not.toHaveProperty("place");
    await user.click(screen.getByRole("button", { name: "Remove market" }));
    expect(rules.markets).toBeUndefined();
  });
});

describe("buying on the table", () => {
  const card = { instance: 7, price: { market: "Market", resource: snap.resources[0].id, amount: 4 } } as MatchCardView;
  const view = (actions: unknown) => ({ activePlayer: 1, actions }) as unknown as MatchView;

  it("shows the price and buys for the viewer when they can", async () => {
    const act = vi.fn();
    const name = `Buy (4 ${snap.resources[0].name})`;
    const { rerender } = render(<BuyCard card={card} view={view({ buy: [7] })} snap={snap} act={act} />);
    await userEvent.click(screen.getByRole("button", { name }));
    expect(act).toHaveBeenCalledWith({ type: "buy", instance: 7 }, undefined);
    rerender(<BuyCard card={card} view={view({})} snap={snap} act={act} />);
    expect(screen.getByRole("button", { name })).toBeDisabled();
    rerender(<BuyCard card={card} view={view(undefined)} snap={snap} act={act} />);
    await userEvent.click(screen.getByRole("button", { name }));
    expect(act).toHaveBeenLastCalledWith({ type: "buy", instance: 7 }, 1);
  });

  it("marks free cards and leaves cards that are not for sale alone", () => {
    const { container, rerender } = render(<PriceBadge card={{ ...card, price: { ...card.price!, amount: 0 } }} snap={snap} />);
    expect(container).toHaveTextContent("free");
    rerender(<PriceBadge card={{ ...card, price: undefined }} snap={snap} />);
    expect(container).toBeEmptyDOMElement();
  });
});

it("shows a market's common deck as a pile", () => {
  const rules = { ...snap.rules, markets: [{ deck: "supply", row: "row" }] } as unknown as GameRules;
  expect(looksLike("supply", "other", rules)).toBe("deck");
  expect(looksLike("row", "other", rules)).toBe("other");
  expect(looksLike("supply", "other", snap.rules)).toBe("other");
});
