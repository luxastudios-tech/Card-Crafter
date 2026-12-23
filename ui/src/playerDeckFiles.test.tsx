import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { PlayerDeck } from "./player/api";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";

const mockPlayer = vi.hoisted(() => ({ decks: vi.fn(), saveDeck: vi.fn(), deleteDeck: vi.fn(), exportDeck: vi.fn(), importDeck: vi.fn(), finishDeck: vi.fn(), packStatus: vi.fn() }));
vi.mock("./player/api", () => ({ playerApi: mockPlayer }));
const mockApi = vi.hoisted(() => ({ getSetup: vi.fn(), listCards: vi.fn(), checkDeck: vi.fn() }));
vi.mock("./api/client", async (orig) => {
  const actual = await orig<typeof import("./api/client")>();
  return { ...actual, api: mockApi };
});
const mockDialogs = vi.hoisted(() => ({ pickDeckFile: vi.fn(), saveDeckFile: vi.fn(), pickFolder: vi.fn() }));
vi.mock("./api/dialogs", () => ({ dialogs: mockDialogs }));

import { PlayerDecks } from "./player/PlayerDecks";

const cards = demoCards();
const id = (n: string) => cards.find((c) => c.name === n)!.id;
const deck = (over: Partial<PlayerDeck> = {}): PlayerDeck => ({
  id: "mine",
  name: "Mine",
  description: "",
  isDemo: false,
  cards: [{ cardId: id("Ember Scout"), count: 3 }],
  leaderId: null,
  createdAt: "",
  updatedAt: "",
  premade: false,
  missingCards: 0,
  ...over,
});

beforeEach(() => {
  [...Object.values(mockPlayer), ...Object.values(mockApi), ...Object.values(mockDialogs)].forEach((f) => f.mockReset());
  mockApi.getSetup.mockResolvedValue(demoSnapshot());
  mockApi.listCards.mockResolvedValue(cards);
  mockApi.checkDeck.mockResolvedValue({ valid: true, size: 3, minSize: 0, maxSize: null, elements: [], rules: [], problems: [] });
  mockPlayer.decks.mockResolvedValue([deck()]);
});

describe("player deck files", () => {
  it("exports a deck to a file", async () => {
    const user = userEvent.setup();
    render(<PlayerDecks canBuild />);
    await user.click(await screen.findByRole("button", { name: "Mine" }));
    mockDialogs.saveDeckFile.mockResolvedValue("/tmp/Mine.cfdeck");
    mockPlayer.exportDeck.mockResolvedValue("/tmp/Mine.cfdeck");
    await user.click(screen.getByRole("button", { name: "Export" }));
    await waitFor(() => expect(mockPlayer.exportDeck).toHaveBeenCalledWith("mine", "/tmp/Mine.cfdeck"));
    expect(mockDialogs.saveDeckFile).toHaveBeenCalledWith("Mine.cfdeck");
    expect(await screen.findByText(/Exported “Mine” to \/tmp\/Mine.cfdeck/)).toBeInTheDocument();
  });

  it("imports a deck file and says what it could not match", async () => {
    const user = userEvent.setup();
    render(<PlayerDecks canBuild />);
    await screen.findByRole("button", { name: "Mine" });
    const imported = deck({ id: "imp", name: "Shared" });
    mockDialogs.pickDeckFile.mockResolvedValue("/tmp/shared.cfdeck");
    mockPlayer.importDeck.mockResolvedValue({ deck: imported, matchedByName: ["ember scout"], unmatched: ["Mystery Card"], otherSource: "Other game" });
    mockPlayer.decks.mockResolvedValue([deck(), imported]);
    await user.click(screen.getByRole("button", { name: "Import deck" }));
    expect(await screen.findByText(/Imported “Shared”/)).toHaveTextContent(/made for “Other game”.*Matched by name: ember scout.*left out: Mystery Card/);
    // The imported deck is shown.
    expect(screen.getByRole("heading", { name: "Shared" })).toBeInTheDocument();
  });

  it("offers print sheets for any deck, and no import in premade-only games", async () => {
    const user = userEvent.setup();
    mockPlayer.decks.mockResolvedValue([deck({ premade: true, name: "Starter", id: "p1" })]);
    render(<PlayerDecks canBuild={false} />);
    await user.click(await screen.findByRole("button", { name: "Starter" }));
    expect(screen.queryByRole("button", { name: "Import deck" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Print sheets" }));
    const dialog = screen.getByRole("dialog", { name: "Print sheets" });
    expect(within(dialog).getByLabelText("Print summary")).toHaveTextContent("3 cards on 1 sheet.");
  });
});

describe("player deck builder", () => {
  it("keeps the card search for the game and enlarges a card on hover", async () => {
    localStorage.clear();
    const user = userEvent.setup();
    render(<PlayerDecks canBuild gameId="game-1" />);
    await user.click(await screen.findByRole("button", { name: "New deck" }));
    await user.type(screen.getByLabelText("Search cards"), "scout");
    expect(screen.queryByRole("button", { name: "Fireball" })).toBeNull();
    await user.hover(screen.getByRole("button", { name: "Ember Scout" }));
    expect(await screen.findByRole("img", { name: "Enlarged Ember Scout" }, { timeout: 2000 })).toBeInTheDocument();
    cleanup();
    render(<PlayerDecks canBuild gameId="game-1" />);
    await user.click(await screen.findByRole("button", { name: "New deck" }));
    expect(screen.getByLabelText("Search cards")).toHaveValue("scout");
    expect(screen.queryByRole("button", { name: "Fireball" })).toBeNull();
    // Another game has its own search.
    cleanup();
    render(<PlayerDecks canBuild gameId="game-2" />);
    await user.click(await screen.findByRole("button", { name: "New deck" }));
    expect(screen.getByLabelText("Search cards")).toHaveValue("");
  });

  it("finishes a deck with cards the player may use", async () => {
    localStorage.clear();
    const user = userEvent.setup();
    const scout = demoCards().find((c) => c.name === "Ember Scout")!;
    const after = { valid: true, size: 2, minSize: 2, maxSize: null, elements: [], rules: [], problems: [] };
    mockPlayer.finishDeck.mockResolvedValue({ adds: [{ cardId: scout.id, count: 2, reasons: ["few cards cost 1"] }], sizeBefore: 0, target: 2, after, learnedFromDecks: 0 });
    render(<PlayerDecks canBuild gameId="game-1" />);
    await user.click(await screen.findByRole("button", { name: "New deck" }));
    await user.click(screen.getByRole("button", { name: "Finish my deck" }));
    await user.click(await screen.findByRole("button", { name: "Add 2 cards" }));
    expect(mockPlayer.finishDeck).toHaveBeenCalledWith({ cards: [], leaderId: null, kind: "primary", formatId: null, deckId: null, target: null, exclude: [] });
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(screen.getByLabelText("Ember Scout copies")).toHaveTextContent("2");
  });
});
