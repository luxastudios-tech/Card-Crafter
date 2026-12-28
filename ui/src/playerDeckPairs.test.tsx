import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { DeckReport } from "./api/types";
import type { PlayerDeck } from "./player/api";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";

const mockPlayer = vi.hoisted(() => ({ decks: vi.fn(), saveDeck: vi.fn(), saveDeckPair: vi.fn(), packStatus: vi.fn() }));
vi.mock("./player/api", () => ({ playerApi: mockPlayer }));
const mockApi = vi.hoisted(() => ({ getSetup: vi.fn(), listCards: vi.fn(), checkDeck: vi.fn(), checkDeckCards: vi.fn() }));
vi.mock("./api/client", async (orig) => {
  const actual = await orig<typeof import("./api/client")>();
  return { ...actual, api: mockApi };
});

import { PlayerDecks } from "./player/PlayerDecks";

const cards = demoCards();
const id = (n: string) => cards.find((c) => c.name === n)!.id;
const deck = (over: Partial<PlayerDeck>): PlayerDeck => ({ id: "m", name: "Mine", description: "", isDemo: false, cards: [{ cardId: id("Ember Scout"), count: 3 }], leaderId: id("Pyros, the Undying Flame"), createdAt: "", updatedAt: "", premade: false, missingCards: 0, ...over });
const report: DeckReport = { valid: true, size: 1, minSize: 1, maxSize: 3, elements: [], rules: [], problems: [] };
const book = [{ cardId: id("Fireball"), count: 1 }];

beforeEach(() => {
  [...Object.values(mockPlayer), ...Object.values(mockApi)].forEach((f) => f.mockReset());
  const snap = demoSnapshot();
  snap.rules.deck.leader = { label: "Hero", leaderStats: true };
  snap.rules.deck.secondary = { primaryLabel: "Main deck", label: "Side deck", zone: "command", shuffle: false, required: true, minSize: 1, maxSize: 3 };
  mockApi.getSetup.mockResolvedValue(snap);
  mockApi.listCards.mockResolvedValue(cards);
  mockApi.checkDeck.mockResolvedValue(report);
  mockApi.checkDeckCards.mockResolvedValue(report);
  mockPlayer.decks.mockResolvedValue([deck({ secondaryId: "s" }), deck({ id: "s", name: "Mine side", kind: "secondary", cards: book })]);
  mockPlayer.saveDeckPair.mockResolvedValue([]);
});

describe("a player's deck and its side deck", () => {
  it("starts a new deck with the side deck the game needs, and saves both", async () => {
    const user = userEvent.setup();
    render(<PlayerDecks canBuild />);
    await user.click(await screen.findByRole("button", { name: "New deck" }));
    await user.click(screen.getByRole("button", { name: "Add Fireball to the Side deck" }));
    await user.click(screen.getByRole("button", { name: "Add Ember Scout" }));
    await user.click(screen.getByRole("button", { name: "Save deck" }));
    await waitFor(() => expect(mockPlayer.saveDeckPair).toHaveBeenCalled());
    const [a, b] = mockPlayer.saveDeckPair.mock.lastCall!;
    expect(a).toMatchObject({ id: null, cards: [{ cardId: id("Ember Scout"), count: 1 }] });
    expect(b).toMatchObject({ id: null, name: "New deck Side deck", kind: "secondary", cards: book });
    expect(mockPlayer.saveDeck).not.toHaveBeenCalled();
  });

  it("empties the side deck for another leader and keeps the main deck", async () => {
    const user = userEvent.setup();
    render(<PlayerDecks canBuild />);
    await user.click((await screen.findAllByRole("button", { name: "Edit" }))[0]);
    const section = screen.getByLabelText("Side deck built with this deck");
    expect(within(section).getByLabelText("Fireball copies in the Side deck")).toHaveTextContent("1");
    await user.click(screen.getByRole("button", { name: "Make Moss Golem the Hero" }));
    expect(screen.getByText(/The Side deck is empty again/)).toBeInTheDocument();
    expect(within(section).queryByLabelText("Fireball copies in the Side deck")).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Save deck" }));
    await waitFor(() => expect(mockPlayer.saveDeckPair).toHaveBeenCalled());
    const [a, b] = mockPlayer.saveDeckPair.mock.lastCall!;
    expect(a).toMatchObject({ id: "m", leaderId: id("Moss Golem"), cards: deck({}).cards });
    expect(b).toMatchObject({ id: "s", cards: [] });
  });
});
