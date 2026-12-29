import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import demoDecks from "../../crates/cardforge-core/demo/decks.json";
import { CARD_BACK_KEY, CARD_KEPT_OUT_KEY, type Deck, type DeckEntry, type DeckInput, type DeckReport } from "./api/types";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";
import { config, info, projectView } from "./test/fixtures";

const mockApi = vi.hoisted(() => ({
  getAppInfo: vi.fn(),
  getConfig: vi.fn(),
  currentProject: vi.fn(),
  getSetup: vi.fn(),
  listCards: vi.fn(),
  listDecks: vi.fn(),
  checkDeck: vi.fn(),
  checkDeckCards: vi.fn(),
  saveDeck: vi.fn(),
  saveDeckPair: vi.fn(),
  duplicateDeck: vi.fn(),
  deleteDeck: vi.fn(),
  exportDeck: vi.fn(),
  importDeck: vi.fn(),
  addDemoDecks: vi.fn(),
  logFrontendError: vi.fn(),
}));
vi.mock("./api/client", async (orig) => {
  const actual = await orig<typeof import("./api/client")>();
  return { ...actual, api: mockApi };
});
const mockDialogs = vi.hoisted(() => ({ pickDeckFile: vi.fn(), saveDeckFile: vi.fn(), pickFolder: vi.fn() }));
vi.mock("./api/dialogs", () => ({ dialogs: mockDialogs }));

import { App } from "./App";
import { pairForLeader } from "./decks/PairSection";

const cards = demoCards();
const byName = (n: string) => cards.find((c) => c.name === n)!;
const decks: Deck[] = demoDecks.map((d) => ({ ...d, isDemo: true, createdAt: "", updatedAt: "" }));
const report = (entries: DeckEntry[]): DeckReport => {
  const size = entries.reduce((n, e) => n + e.count, 0);
  const problems = size < 15 ? [{ kind: "tooFew" as const, message: `the deck has ${size} cards; it needs at least 15` }] : [];
  return { valid: problems.length === 0, size, minSize: 15, maxSize: 40, elements: [], rules: [], problems };
};

beforeEach(() => {
  // Collection filters are kept per project between visits; each test starts with none.
  localStorage.clear();
  Object.values(mockApi).forEach((f) => f.mockReset());
  Object.values(mockDialogs).forEach((f) => f.mockReset());
  mockApi.getAppInfo.mockResolvedValue(info);
  mockApi.getConfig.mockResolvedValue(config);
  mockApi.currentProject.mockResolvedValue(projectView);
  mockApi.getSetup.mockResolvedValue(demoSnapshot());
  mockApi.listCards.mockResolvedValue(cards);
  mockApi.listDecks.mockResolvedValue(decks);
  mockApi.checkDeck.mockImplementation(async (id: string) => report(decks.find((d) => d.id === id)!.cards));
  mockApi.checkDeckCards.mockImplementation(async (entries: DeckEntry[]) => report(entries));
  mockApi.logFrontendError.mockResolvedValue(undefined);
});

function go(path = "#/decks") {
  window.location.hash = path;
  render(<App />);
}

describe("deck builder", () => {
  it("lists saved decks with their check results and opens one", async () => {
    const user = userEvent.setup();
    go();
    const list = await screen.findByLabelText("Decks");
    expect(within(list).getAllByText("Valid")).toHaveLength(10);
    await user.click(within(list).getByRole("button", { name: "Fire demo deck" }));
    expect(await screen.findByDisplayValue("Fire demo deck")).toBeInTheDocument();
    const deck = screen.getByLabelText("Deck");
    expect(within(deck).getByLabelText("Ember Scout copies")).toHaveTextContent("4");
    expect(await within(deck).findByText("75 cards")).toBeInTheDocument();
  });

  it("builds a new deck from the collection, shows problems live and saves it", async () => {
    const user = userEvent.setup();
    go("#/decks/new");
    const collection = await screen.findByLabelText("Collection");
    await user.type(within(collection).getByLabelText("Search cards"), "ember");
    await user.click(within(collection).getByRole("button", { name: "Add Ember Scout" }));
    await user.click(within(collection).getByRole("button", { name: "Add Ember Scout" }));
    const deck = screen.getByLabelText("Deck");
    expect(within(deck).getByLabelText("Ember Scout copies")).toHaveTextContent("2");
    expect(await within(deck).findByText(/needs at least 15/)).toBeInTheDocument();
    await user.click(within(deck).getByRole("button", { name: "Remove one Ember Scout" }));
    expect(within(deck).getByLabelText("Ember Scout copies")).toHaveTextContent("1");

    await user.type(within(deck).getByLabelText("Deck name"), "My burn");
    const savedDeck: Deck = { id: "d-new", name: "My burn", description: "", isDemo: false, cards: [{ cardId: byName("Ember Scout").id, count: 1 }], createdAt: "", updatedAt: "" };
    mockApi.saveDeck.mockResolvedValue(savedDeck);
    mockApi.listDecks.mockResolvedValue([...decks, savedDeck]);
    await user.click(within(deck).getByRole("button", { name: "Save deck" }));
    await waitFor(() => expect(mockApi.saveDeck).toHaveBeenCalled());
    const input: DeckInput = mockApi.saveDeck.mock.lastCall![0];
    expect(input).toEqual({ id: null, name: "My burn", description: "", cards: [{ cardId: byName("Ember Scout").id, count: 1 }], leaderId: null });
    expect(await screen.findByText(/Saved “My burn”/)).toBeInTheDocument();
    expect(within(screen.getByLabelText("Decks")).getByRole("button", { name: "My burn" })).toBeInTheDocument();
  });

  it("tags decks as primary or secondary with the game's own names", async () => {
    const user = userEvent.setup();
    const snap = demoSnapshot();
    snap.rules.deck.secondary = { primaryLabel: "Main", label: "Extra", zone: "leader", shuffle: false, required: false, minSize: 0, maxSize: 15 };
    mockApi.getSetup.mockResolvedValue(snap);
    go("#/decks/new");
    const deck = await screen.findByLabelText("Deck");
    expect(within(screen.getByLabelText("Decks")).getAllByText("Main").length).toBeGreaterThan(0);
    await user.selectOptions(within(deck).getByLabelText("Deck kind"), "secondary");
    expect(within(deck).getByRole("option", { name: "Extra" })).toBeInTheDocument();
    await waitFor(() => expect(mockApi.checkDeckCards).toHaveBeenLastCalledWith([], null, "secondary"));
    await user.type(within(deck).getByLabelText("Deck name"), "Extras");
    mockApi.saveDeck.mockResolvedValue({ id: "d-x", name: "Extras", description: "", isDemo: false, cards: [], kind: "secondary", createdAt: "", updatedAt: "" });
    await user.click(within(deck).getByRole("button", { name: "Save deck" }));
    await waitFor(() => expect(mockApi.saveDeck).toHaveBeenCalled());
    expect(mockApi.saveDeck.mock.lastCall![0]).toMatchObject({ name: "Extras", kind: "secondary", leaderId: null });
  });

  it("builds a spell book together with the main deck and saves both", async () => {
    const user = userEvent.setup();
    const snap = demoSnapshot();
    snap.rules.deck.secondary = { primaryLabel: "Main deck", label: "Spell book", zone: "leader", shuffle: false, required: false, minSize: 0, maxSize: 3 };
    mockApi.getSetup.mockResolvedValue(snap);
    go("#/decks/new");
    const deck = await screen.findByLabelText("Deck");
    const section = within(deck).getByLabelText("Spell book built with this deck");
    await user.type(within(deck).getByLabelText("Deck name"), "Tim");
    await user.selectOptions(within(section).getByLabelText("Paired Spell book"), "__new");
    expect(within(section).getByLabelText("Spell book name")).toHaveValue("Tim Spell book");
    const collection = screen.getByLabelText("Collection");
    await user.type(within(collection).getByLabelText("Search cards"), "fireball");
    await user.click(within(collection).getByRole("button", { name: "Add Fireball to the Spell book" }));
    await user.click(within(collection).getByRole("button", { name: "Add Fireball to the Spell book" }));
    await user.click(within(collection).getByRole("button", { name: "Add Fireball" }));
    expect(within(section).getByLabelText("Fireball copies in the Spell book")).toHaveTextContent("2");
    expect(within(deck).getByLabelText("Fireball copies")).toHaveTextContent("1");
    await waitFor(() => expect(mockApi.checkDeckCards).toHaveBeenCalledWith([{ cardId: byName("Fireball").id, count: 2 }], null, "secondary"));

    const main: Deck = { id: "d-tim", name: "Tim", description: "", isDemo: false, cards: [{ cardId: byName("Fireball").id, count: 1 }], secondaryId: "d-book", createdAt: "", updatedAt: "" };
    const book: Deck = { id: "d-book", name: "Tim Spell book", description: "", isDemo: false, kind: "secondary", cards: [{ cardId: byName("Fireball").id, count: 2 }], createdAt: "", updatedAt: "" };
    mockApi.saveDeckPair.mockResolvedValue([main, book]);
    mockApi.listDecks.mockResolvedValue([...decks, main, book]);
    await user.click(within(deck).getByRole("button", { name: "Save deck" }));
    await waitFor(() => expect(mockApi.saveDeckPair).toHaveBeenCalled());
    const [a, b] = mockApi.saveDeckPair.mock.lastCall!;
    expect(a).toMatchObject({ id: null, name: "Tim", cards: [{ cardId: byName("Fireball").id, count: 1 }] });
    expect(b).toEqual({ id: null, name: "Tim Spell book", description: "", cards: [{ cardId: byName("Fireball").id, count: 2 }], kind: "secondary" });
    expect(mockApi.saveDeck).not.toHaveBeenCalled();
    expect(await screen.findByText(/Saved “Tim” and its Spell book “Tim Spell book”/)).toBeInTheDocument();
  });

  it("empties the paired deck when another leader leads, and leaves the main deck", async () => {
    const user = userEvent.setup();
    const snap = demoSnapshot();
    snap.rules.deck.leader = { label: "Commander", leaderStats: true };
    snap.rules.deck.secondary = { primaryLabel: "Main deck", label: "Spell book", zone: "command", shuffle: false, required: true, minSize: 0, maxSize: 3 };
    mockApi.getSetup.mockResolvedValue(snap);
    const pyra = byName("Pyros, the Undying Flame");
    const next = byName("Moss Golem");
    const fireball = [{ cardId: byName("Fireball").id, count: 1 }];
    const main: Deck = { id: "m", name: "Hero", description: "", isDemo: false, cards: fireball, leaderId: pyra.id, secondaryId: "b", createdAt: "", updatedAt: "" };
    const book: Deck = { id: "b", name: "Book", description: "", isDemo: false, cards: fireball, kind: "secondary", leaderId: pyra.id, createdAt: "", updatedAt: "" };
    mockApi.listDecks.mockResolvedValue([main, book]);
    mockApi.checkDeck.mockResolvedValue(report(fireball));
    mockApi.saveDeckPair.mockResolvedValue([main, book]);
    go("#/decks/m");
    const deck = await screen.findByLabelText("Deck");
    const section = within(deck).getByLabelText("Spell book built with this deck");
    expect(within(section).getByLabelText("Fireball copies in the Spell book")).toHaveTextContent("1");
    await user.click(within(screen.getByLabelText("Collection")).getByRole("button", { name: `Make ${next.name} the Commander` }));
    expect(await screen.findByText(/The Spell book is empty again/)).toBeInTheDocument();
    expect(within(section).queryByLabelText("Fireball copies in the Spell book")).not.toBeInTheDocument();
    await user.click(within(deck).getByRole("button", { name: "Save deck" }));
    await waitFor(() => expect(mockApi.saveDeckPair).toHaveBeenCalled());
    const [a, b] = mockApi.saveDeckPair.mock.lastCall!;
    expect(a).toMatchObject({ id: "m", leaderId: next.id, cards: fireball });
    expect(b).toMatchObject({ id: "b", cards: [] });
  });

  it("picks a leader when the game has a leader rule and checks the deck with it", async () => {
    const user = userEvent.setup();
    const snap = demoSnapshot();
    snap.rules.deck.leader = { label: "Commander", matchElements: true, eligible: { tags: ["Legendary"] } };
    mockApi.getSetup.mockResolvedValue(snap);
    const pyra = byName("Pyros, the Undying Flame");
    const fire = snap.elements.find((e) => e.name === "Fire")!.id;
    mockApi.checkDeckCards.mockImplementation(async (entries: DeckEntry[], leaderId?: string | null) => ({
      ...report(entries),
      leader: { label: "Commander", cardId: leaderId ?? null, elements: leaderId ? [fire] : [], allowedElements: leaderId ? [fire] : [], countsTowardSize: false },
    }));
    go("#/decks/new");
    const collection = await screen.findByLabelText("Collection");
    const panel = screen.getByLabelText("Commander");
    expect(within(panel).getByText(/Choose one with ★/)).toBeInTheDocument();
    await user.click(within(collection).getByRole("button", { name: "Make Pyros, the Undying Flame the Commander" }));
    await waitFor(() => expect(mockApi.checkDeckCards).toHaveBeenLastCalledWith([], pyra.id));
    expect(within(panel).getByRole("button", { name: "Pyros, the Undying Flame" })).toBeInTheDocument();
    expect(await within(panel).findByText(/Cards must use only Fire/)).toBeInTheDocument();
    // Filter the collection to cards that fit the leader.
    await user.click(await within(collection).findByLabelText("Only cards that fit the Commander"));
    expect(within(collection).queryByRole("button", { name: "Brook Sprite" })).not.toBeInTheDocument();
    expect(within(collection).getByRole("button", { name: "Ember Scout" })).toBeInTheDocument();
    expect(within(collection).getByRole("button", { name: "Iron Blade" })).toBeInTheDocument();

    const deck = screen.getByLabelText("Deck");
    await user.type(within(deck).getByLabelText("Deck name"), "Pyros");
    mockApi.saveDeck.mockResolvedValue({ id: "d-pyra", name: "Pyros", description: "", isDemo: false, cards: [], leaderId: pyra.id, createdAt: "", updatedAt: "" });
    await user.click(within(deck).getByRole("button", { name: "Save deck" }));
    await waitFor(() => expect(mockApi.saveDeck).toHaveBeenCalled());
    expect(mockApi.saveDeck.mock.lastCall![0].leaderId).toBe(pyra.id);
  });

  it("keeps the collection filters for the project when the deck builder is opened again", async () => {
    const user = userEvent.setup();
    go("#/decks/new");
    let collection = await screen.findByLabelText("Collection");
    await user.type(within(collection).getByLabelText("Search cards"), "fire");
    await user.selectOptions(within(collection).getByLabelText("Card type filter"), "Spell");
    cleanup();
    go("#/decks/new");
    collection = await screen.findByLabelText("Collection");
    expect(within(collection).getByLabelText("Search cards")).toHaveValue("fire");
    expect(within(collection).getByRole("option", { name: "Spell" })).toHaveProperty("selected", true);
    expect(within(collection).getByRole("button", { name: "Add Fireball" })).toBeInTheDocument();
    expect(within(collection).queryByRole("button", { name: "Add Ember Scout" })).toBeNull();
    await user.click(within(collection).getByRole("button", { name: "Clear filters" }));
    expect(within(collection).getByLabelText("Search cards")).toHaveValue("");
    expect(within(collection).getByRole("button", { name: "Add Ember Scout" })).toBeInTheDocument();
  });

  it("enlarges a card while the pointer rests on it, with its back side, and previews both sides", async () => {
    const user = userEvent.setup();
    const two = cards.map((c) => (c.name === "Fireball" ? { ...c, values: { ...c.values, [CARD_BACK_KEY]: { mode: "info", name: "Fireball lore", values: {} } } } : c));
    mockApi.listCards.mockResolvedValue(two);
    go("#/decks/new");
    const collection = await screen.findByLabelText("Collection");
    await user.hover(within(collection).getByRole("button", { name: "Ember Scout" }));
    expect(await screen.findByRole("img", { name: "Enlarged Ember Scout" }, { timeout: 2000 })).toBeInTheDocument();
    await user.hover(within(collection).getByRole("button", { name: "Fireball" }));
    expect(await screen.findByRole("img", { name: "Enlarged Fireball, both sides" }, { timeout: 2000 })).toBeInTheDocument();
    expect(screen.queryByRole("img", { name: "Enlarged Ember Scout" })).toBeNull();
    await user.unhover(within(collection).getByRole("button", { name: "Fireball" }));
    await user.hover(screen.getByLabelText("Deck name"));
    await waitFor(() => expect(screen.queryByRole("img", { name: /^Enlarged/ })).toBeNull());
    await user.click(within(collection).getByRole("button", { name: "Fireball" }));
    const preview = within(collection).getByLabelText("Card preview");
    expect(within(preview).getByLabelText("Fireball, both sides")).toBeInTheDocument();
    expect(within(preview).getByLabelText("Back side: Fireball lore")).toBeInTheDocument();
  });

  it("filters the collection by card type", async () => {
    const user = userEvent.setup();
    go("#/decks/new");
    const collection = await screen.findByLabelText("Collection");
    await user.selectOptions(within(collection).getByLabelText("Card type filter"), "Spell");
    expect(within(collection).queryByRole("button", { name: "Add Ember Scout" })).toBeNull();
    expect(within(collection).getByRole("button", { name: "Add Fireball" })).toBeInTheDocument();
  });

  it("leaves out cards that only come up during a match", async () => {
    const snap = demoSnapshot();
    const spell = snap.cardTypes.find((t) => t.name === "Spell")!;
    spell.data = { ...spell.data, restrictions: { ...spell.data.restrictions, keptOut: true } };
    mockApi.getSetup.mockResolvedValue(snap);
    mockApi.listCards.mockResolvedValue(cards.map((c) => (c.name === "Ember Scout" ? { ...c, values: { ...c.values, [CARD_KEPT_OUT_KEY]: true } } : c)));
    go("#/decks/new");
    const collection = await screen.findByLabelText("Collection");
    expect(await within(collection).findByRole("button", { name: "Add Stone Brute" })).toBeInTheDocument();
    expect(within(collection).queryByRole("button", { name: "Add Ember Scout" })).toBeNull();
    expect(within(collection).queryByRole("button", { name: "Add Fireball" })).toBeNull();
  });

  it("asks before discarding unsaved changes", async () => {
    const user = userEvent.setup();
    go(`#/decks/${decks[0].id}`);
    const deck = await screen.findByLabelText("Deck");
    await user.click(await within(deck).findByRole("button", { name: "Add one Ember Scout" }));
    await user.click(within(screen.getByLabelText("Decks")).getByRole("button", { name: "Water demo deck" }));
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText(/Discard the changes/)).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Cancel" }));
    expect(screen.getByDisplayValue("Fire demo deck")).toBeInTheDocument();
    await user.click(within(screen.getByLabelText("Decks")).getByRole("button", { name: "Water demo deck" }));
    await user.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Discard changes" }));
    expect(await screen.findByDisplayValue("Water demo deck")).toBeInTheDocument();
  });

  it("duplicates, exports and deletes (after confirmation) a deck", async () => {
    const user = userEvent.setup();
    go(`#/decks/${decks[0].id}`);
    const deck = await screen.findByLabelText("Deck");
    await within(deck).findByDisplayValue("Fire demo deck");

    const copy: Deck = { ...decks[0], id: "copy", name: "Fire demo deck (copy)", isDemo: false };
    mockApi.duplicateDeck.mockResolvedValue(copy);
    mockApi.listDecks.mockResolvedValue([...decks, copy]);
    await user.click(within(deck).getByRole("button", { name: "Duplicate" }));
    expect(await screen.findByDisplayValue("Fire demo deck (copy)")).toBeInTheDocument();

    mockDialogs.saveDeckFile.mockResolvedValue("/tmp/fire.cfdeck");
    mockApi.exportDeck.mockResolvedValue("/tmp/fire.cfdeck");
    // Buttons wait until the copy is made.
    await waitFor(() => expect(screen.getByRole("button", { name: "Export" })).toBeEnabled());
    await user.click(screen.getByRole("button", { name: "Export" }));
    await waitFor(() => expect(mockApi.exportDeck).toHaveBeenCalledWith("copy", "/tmp/fire.cfdeck"));

    mockApi.deleteDeck.mockResolvedValue(undefined);
    mockApi.listDecks.mockResolvedValue(decks);
    await user.click(screen.getByRole("button", { name: "Delete" }));
    expect(mockApi.deleteDeck).not.toHaveBeenCalled();
    await user.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Delete deck" }));
    await waitFor(() => expect(mockApi.deleteDeck).toHaveBeenCalledWith("copy", true));
    expect(await screen.findByText(/Deleted “Fire demo deck \(copy\)”/)).toBeInTheDocument();
  });

  it("leaves the open deck's spell book alone when that deck is duplicated or another is imported", async () => {
    const user = userEvent.setup();
    const snap = demoSnapshot();
    snap.rules.deck.secondary = { primaryLabel: "Main deck", label: "Spell book", zone: "leader", shuffle: false, required: false, minSize: 0, maxSize: 3 };
    mockApi.getSetup.mockResolvedValue(snap);
    const book: Deck = { ...decks[1], id: "book", name: "Fire book", kind: "secondary", isDemo: false };
    const main: Deck = { ...decks[0], secondaryId: "book" };
    const all = [main, decks[1], book];
    mockApi.listDecks.mockResolvedValue(all);
    go(`#/decks/${main.id}`);
    expect(await screen.findByLabelText("Spell book name")).toHaveValue("Fire book");

    const book2: Deck = { ...book, id: "book2", name: "Fire book (copy)" };
    const copy: Deck = { ...main, id: "copy", name: "Fire demo deck (copy)", isDemo: false, secondaryId: "book2" };
    mockApi.duplicateDeck.mockResolvedValue(copy);
    mockApi.listDecks.mockResolvedValue([...all, copy, book2]);
    await user.click(screen.getByRole("button", { name: "Duplicate" }));
    expect(await screen.findByDisplayValue("Fire demo deck (copy)")).toBeInTheDocument();
    expect(screen.getByLabelText("Spell book name")).toHaveValue("Fire book (copy)");
    expect(screen.queryByText("Unsaved changes")).not.toBeInTheDocument();

    const imported: Deck = { ...decks[0], id: "imp", name: "Shared", isDemo: false };
    mockDialogs.pickDeckFile.mockResolvedValue("/tmp/shared.cfdeck");
    mockApi.importDeck.mockResolvedValue({ deck: imported, matchedByName: [], unmatched: [] });
    mockApi.listDecks.mockResolvedValue([...all, copy, book2, imported]);
    await waitFor(() => expect(screen.getByRole("button", { name: "Import deck" })).toBeEnabled());
    await user.click(screen.getByRole("button", { name: "Import deck" }));
    expect(await screen.findByDisplayValue("Shared")).toBeInTheDocument();
    expect(screen.getByLabelText("Paired Spell book")).toHaveValue("");
  });

  it("imports a deck file and reports cards it could not match", async () => {
    const user = userEvent.setup();
    go();
    await screen.findByLabelText("Decks");
    const imported: Deck = { ...decks[0], id: "imp", name: "Shared", isDemo: false };
    mockDialogs.pickDeckFile.mockResolvedValue("/tmp/shared.cfdeck");
    mockApi.importDeck.mockResolvedValue({ deck: imported, matchedByName: ["ember scout"], unmatched: ["Mystery Card"] });
    mockApi.listDecks.mockResolvedValue([...decks, imported]);
    await user.click(screen.getByRole("button", { name: "Import deck" }));
    expect(await screen.findByText(/Not in this project, left out: Mystery Card/)).toBeInTheDocument();
    expect(screen.getByText(/Matched by name: ember scout/)).toBeInTheDocument();
    expect(await screen.findByDisplayValue("Shared")).toBeInTheDocument();
  });

  it("says when an imported deck was made for another game", async () => {
    const user = userEvent.setup();
    go();
    await screen.findByLabelText("Decks");
    const imported: Deck = { ...decks[0], id: "imp", name: "Shared", isDemo: false };
    mockDialogs.pickDeckFile.mockResolvedValue("/tmp/shared.cfdeck");
    mockApi.importDeck.mockResolvedValue({ deck: imported, matchedByName: [], unmatched: [], otherSource: "Other game" });
    mockApi.listDecks.mockResolvedValue([...decks, imported]);
    await user.click(screen.getByRole("button", { name: "Import deck" }));
    expect(await screen.findByText(/made for “Other game”, so cards were matched by name/)).toBeInTheDocument();
  });

  it("opens print sheets for the open deck", async () => {
    const user = userEvent.setup();
    go(`#/decks/${decks[0].id}`);
    const deck = await screen.findByLabelText("Deck");
    await within(deck).findByDisplayValue("Fire demo deck");
    await user.click(within(deck).getByRole("button", { name: "Print sheets" }));
    const dialog = screen.getByRole("dialog", { name: "Print sheets" });
    // 75 cards and the leader, nine to a page.
    expect(within(dialog).getByLabelText("Print summary")).toHaveTextContent(/^76 cards on 9 sheets/);
    await user.click(within(dialog).getByRole("button", { name: "Cancel" }));
    expect(screen.queryByRole("dialog", { name: "Print sheets" })).not.toBeInTheDocument();
  });

  it("offers the demo decks when there are none", async () => {
    const user = userEvent.setup();
    mockApi.listDecks.mockResolvedValue([]);
    mockApi.addDemoDecks.mockResolvedValue(5);
    go();
    const btn = await screen.findByRole("button", { name: "Add the demo decks" });
    mockApi.listDecks.mockResolvedValue(decks);
    await user.click(btn);
    expect(await screen.findByText("Added 5 demo decks.")).toBeInTheDocument();
    expect(within(screen.getByLabelText("Decks")).getByRole("button", { name: "Air demo deck" })).toBeInTheDocument();
  });
});

describe("a paired deck under another leader", () => {
  const snap = demoSnapshot();
  snap.rules.deck.leader = { label: "Commander", leaderStats: true };
  const pair = { id: "b", name: "Book", description: "", cards: [{ cardId: "c", count: 2 }], prints: { c: { foil: 1 } } };
  const main = { id: "m", secondaryId: "b" } as Deck;

  it("starts again empty, except for the first leader or the same one", () => {
    expect(pairForLeader(pair, "x", "y", "m", [main], snap)).toEqual({ id: "b", name: "Book", description: "", cards: [] });
    expect(pairForLeader(pair, null, "y", "m", [main], snap)).toBe(pair);
    expect(pairForLeader(pair, "x", "x", "m", [main], snap)).toBe(pair);
  });

  it("leaves a deck another main deck uses alone", () => {
    expect(pairForLeader(pair, "x", "y", "m", [main, { ...main, id: "other" }], snap)).toMatchObject({ id: null, name: "Book (new)", cards: [] });
  });

  it("stays as it is where leaders don't set its rules", () => {
    const plain = demoSnapshot();
    plain.rules.deck.leader = { label: "Commander" };
    expect(pairForLeader(pair, "x", "y", "m", [main], plain)).toBe(pair);
  });
});

describe("picking a paired deck for a match", () => {
  it("picks the main deck's spell book too", async () => {
    const { pickDeck } = await import("./routes/TestBench");
    const main: Deck = { id: "m", name: "Tim", description: "", isDemo: false, cards: [], secondaryId: "b", createdAt: "", updatedAt: "" };
    const book: Deck = { id: "b", name: "Book", description: "", isDemo: false, cards: [], kind: "secondary", createdAt: "", updatedAt: "" };
    const plain: Deck = { ...main, id: "p", secondaryId: null };
    const setup = { deckIds: ["", ""] as [string, string], secondaryIds: ["", "x"] as [string, string] };
    expect(pickDeck(setup, 1, "m", [main, book, plain])).toEqual({ deckIds: ["", "m"], secondaryIds: ["", "b"] });
    // A deck that isn't paired leaves the choice alone.
    expect(pickDeck(setup, 1, "p", [main, book, plain])).toEqual({ deckIds: ["", "p"], secondaryIds: ["", "x"] });
    // A paired deck whose spell book is gone does too.
    expect(pickDeck(setup, 0, "m", [main, plain]).secondaryIds).toEqual(["", "x"]);
  });
});
