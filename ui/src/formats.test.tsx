// Several formats per game: the Rules tab, the Deck Builder, the Player's
// decks and starting a match in one of them.
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Deck, GameRules, SetupSnapshot } from "./api/types";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";
import { config, info, projectView } from "./test/fixtures";

const names = ["getAppInfo", "getConfig", "currentProject", "listAssets", "getSetup", "listCards", "listDecks", "checkDeck", "checkDeckCards", "saveDeck", "saveRules", "logFrontendError", "tableMatchView", "savedTableMatch", "startTableMatch", "testMatchView", "startTestMatch", "customEffectReport", "listTestReplays"];
const mockApi = vi.hoisted(() => new Proxy({} as Record<string, ReturnType<typeof vi.fn>>, { get: (t, k: string) => (t[k] ??= vi.fn()) }));
vi.mock("./api/client", async (orig) => {
  const actual = await orig<typeof import("./api/client")>();
  return { ...actual, api: mockApi };
});
const mockPlayer = vi.hoisted(() => ({ decks: vi.fn(), saveDeck: vi.fn() }));
vi.mock("./player/api", () => ({ playerApi: mockPlayer }));

import { App } from "./App";
import { PlayerDecks } from "./player/PlayerDecks";
import { RulesEditor } from "./setup/RulesEditor";
import { decksFor, newFormatName, rulesFor, setThroughFormat } from "./setup/formats";

const cards = demoCards();
const scout = cards.find((c) => c.name === "Ember Scout")!;
const ok = { valid: true, size: 10, minSize: 0, maxSize: null, elements: [], rules: [], problems: [] };

/** The demo game with a "Quick" format: no leader and small decks. */
function quickSnap(): SetupSnapshot {
  const snap = demoSnapshot();
  snap.rules = {
    ...snap.rules,
    formats: [{ id: "quick", name: "Quick", deck: { minSize: 10, maxSize: 12, maxCopies: 12, maxCopiesByRarity: {} } }],
  };
  return snap;
}
const deck = (id: string, name: string, formatId?: string): Deck => ({ id, name, description: "", isDemo: false, cards: [{ cardId: scout.id, count: 10 }], ...(formatId ? { formatId } : {}), createdAt: "", updatedAt: "" });
const decks = [deck("a", "Slow A"), deck("b", "Slow B"), deck("c", "Fast C", "quick"), deck("d", "Fast D", "quick")];

beforeEach(() => {
  localStorage.clear();
  names.forEach((n) => mockApi[n].mockReset().mockResolvedValue(undefined));
  mockApi.getAppInfo.mockResolvedValue(info);
  mockApi.getConfig.mockResolvedValue(config);
  mockApi.currentProject.mockResolvedValue(projectView);
  mockApi.listAssets.mockResolvedValue([]);
  mockApi.getSetup.mockResolvedValue(quickSnap());
  mockApi.listCards.mockResolvedValue(cards);
  mockApi.listDecks.mockResolvedValue(decks);
  mockApi.checkDeck.mockResolvedValue(ok);
  mockApi.checkDeckCards.mockResolvedValue(ok);
  mockApi.tableMatchView.mockResolvedValue(null);
  mockApi.testMatchView.mockResolvedValue(null);
  mockApi.savedTableMatch.mockResolvedValue(null);
  mockApi.customEffectReport.mockResolvedValue({ warnings: [] });
  mockApi.listTestReplays.mockResolvedValue([]);
  Object.values(mockPlayer).forEach((f) => f.mockReset());
});

describe("formats", () => {
  it("follow the main rules except for their own parts", () => {
    const r = quickSnap().rules;
    const quick = rulesFor(r, "quick");
    expect(quick.deck.minSize).toBe(10);
    expect(quick.setup).toBe(r.setup);
    expect(rulesFor(r, "gone")).toBe(r);
    // Changes seen through a format stay in the parts it owns.
    const next = setThroughFormat(r, "quick", { ...quick, deck: { ...quick.deck, minSize: 8 }, setup: { ...quick.setup, startingHand: 1 } });
    expect(next.formats![0].deck!.minSize).toBe(8);
    expect(next.formats![0].setup).toBeUndefined();
    expect(next.deck).toBe(r.deck);
    expect(next.setup).toBe(r.setup);
    expect(decksFor(r, decks, "quick").map((d) => d.id)).toEqual(["c", "d"]);
    expect(decksFor(r, decks, "").map((d) => d.id)).toEqual(["a", "b"]);
    expect(decksFor(demoSnapshot().rules, decks, "")).toHaveLength(4);
    expect(newFormatName({ ...r, formats: [{ id: "x", name: "format 2" }] })).toBe("Format 3");
  });

  it("are added, given their own rules and saved in the Rules tab", async () => {
    const user = userEvent.setup();
    const snap = demoSnapshot();
    mockApi.saveRules.mockImplementation(async () => undefined);
    render(<RulesEditor snap={snap} onSaved={async () => undefined} />);
    await user.click(screen.getByRole("button", { name: "Add format" }));
    const name = screen.getByLabelText("Format name");
    await user.clear(name);
    await user.type(name, "Quick");
    // Only the parts a format can change are offered.
    expect(screen.queryByRole("button", { name: /^▸Zones/ })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /Deck building/ }));
    expect(screen.getByText(/The same as Standard, also when/)).toBeInTheDocument();
    expect(screen.queryByLabelText("Minimum deck size")).not.toBeInTheDocument();
    await user.click(screen.getByLabelText("Quick has its own rules for building decks"));
    const min = screen.getByLabelText("Minimum deck size");
    expect(min).toHaveValue(snap.rules.deck.minSize);
    await user.clear(min);
    await user.type(min, "10");
    // The main rules are as they were.
    await user.click(screen.getByRole("button", { name: "Standard" }));
    expect(screen.getByLabelText("Minimum deck size")).toHaveValue(snap.rules.deck.minSize);
    await user.type(screen.getByLabelText("Name of the main format"), "Full");
    await user.click(screen.getByRole("button", { name: "Save rules" }));
    const saved = mockApi.saveRules.mock.lastCall![0] as GameRules;
    expect(saved.mainFormat).toBe("Full");
    expect(saved.deck).toEqual(snap.rules.deck);
    expect(saved.formats).toHaveLength(1);
    expect(saved.formats![0]).toMatchObject({ name: "Quick", deck: { ...snap.rules.deck, minSize: 10 } });
    expect(saved.formats![0].id).toMatch(/^f_[0-9a-f]{12}$/);
    expect(saved.formats![0].setup).toBeUndefined();
    // Without formats the rules are exactly what they were.
    await user.click(screen.getByRole("button", { name: "Quick" }));
    await user.click(screen.getByRole("button", { name: "Delete this format" }));
    expect(screen.getByRole("button", { name: "Save rules" })).toBeDisabled();
  });

  it("decide which rules a deck is built by", async () => {
    const user = userEvent.setup();
    window.location.hash = "#/decks/a";
    render(<App />);
    const editor = await screen.findByLabelText("Deck");
    expect(within(editor).getByLabelText("Leader")).toBeInTheDocument();
    expect(within(screen.getByLabelText("Decks")).getAllByText("Quick")).toHaveLength(2);
    await user.selectOptions(within(editor).getByLabelText("Format"), "Quick");
    // Quick has no leader, and the check runs by its rules.
    expect(within(editor).queryByLabelText("Leader")).not.toBeInTheDocument();
    await waitFor(() => expect(mockApi.checkDeckCards).toHaveBeenLastCalledWith([{ cardId: scout.id, count: 10 }], null, "primary", "quick"));
    mockApi.saveDeck.mockResolvedValue(deck("a", "Slow A", "quick"));
    await user.click(within(editor).getByRole("button", { name: "Save deck" }));
    await waitFor(() => expect(mockApi.saveDeck).toHaveBeenCalled());
    expect(mockApi.saveDeck.mock.lastCall![0]).toMatchObject({ id: "a", formatId: "quick" });
  });

  it.each([
    ["#/game", "startTableMatch"],
    ["#/bench", "startTestMatch"],
  ])("start a match with that format's decks (%s)", async (path, start) => {
    const user = userEvent.setup();
    mockApi[start].mockRejectedValue(new Error("stop here"));
    window.location.hash = path;
    render(<App />);
    const first = await screen.findByLabelText("Player 1 deck");
    expect(within(first).queryByText(/Fast C/)).not.toBeInTheDocument();
    await user.selectOptions(first, "a");
    await user.selectOptions(screen.getByLabelText("Format"), "Quick");
    // The other format's deck is no longer chosen.
    expect(screen.getByLabelText("Player 1 deck")).toHaveValue("");
    expect(screen.getByRole("button", { name: "Start match" })).toBeDisabled();
    await user.selectOptions(screen.getByLabelText("Player 1 deck"), "c");
    await user.selectOptions(screen.getByLabelText("Player 2 deck"), "d");
    await user.click(screen.getByRole("button", { name: "Start match" }));
    await waitFor(() => expect(mockApi[start]).toHaveBeenCalled());
    expect(mockApi[start].mock.lastCall![0]).toMatchObject({ format: "quick", leaders: [null, null] });
  });

  it("are hidden in a game without any, and nothing is sent", async () => {
    const user = userEvent.setup();
    mockApi.getSetup.mockResolvedValue(demoSnapshot());
    mockApi.startTableMatch.mockRejectedValue(new Error("stop here"));
    window.location.hash = "#/game";
    render(<App />);
    await user.selectOptions(await screen.findByLabelText("Player 1 deck"), "a");
    await user.selectOptions(screen.getByLabelText("Player 2 deck"), "b");
    expect(screen.queryByLabelText("Format")).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Start match" }));
    await waitFor(() => expect(mockApi.startTableMatch).toHaveBeenCalled());
    expect("format" in mockApi.startTableMatch.mock.lastCall![0]).toBe(false);
  });

  it("are chosen for a player's own deck in the Player", async () => {
    const user = userEvent.setup();
    mockPlayer.decks.mockResolvedValue([{ ...decks[2], premade: true, missingCards: 0 }]);
    mockPlayer.saveDeck.mockResolvedValue(undefined);
    render(<PlayerDecks canBuild gameId="g" />);
    expect(await screen.findByText(/10 cards · Quick/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Copy" }));
    expect(screen.getByLabelText("Format")).toHaveValue("quick");
    expect(screen.queryByLabelText("Leader")).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Save deck" }));
    await waitFor(() => expect(mockPlayer.saveDeck).toHaveBeenCalled());
    expect(mockPlayer.saveDeck.mock.lastCall![0]).toMatchObject({ name: "Fast C (copy)", formatId: "quick" });
  });
});
