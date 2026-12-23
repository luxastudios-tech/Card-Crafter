import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import demoDecks from "../../crates/cardforge-core/demo/decks.json";
import type { Deck, SetupSnapshot } from "./api/types";
import { addCard, attach, cardsAt, hostsFor, places, removeCard, setCard, shiftCard, tidy, uniqueName, type Scenario, type ScenarioData } from "./scenarios/model";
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
  customEffectReport: vi.fn(),
  testMatchView: vi.fn(),
  listTestReplays: vi.fn(),
  startTestMatch: vi.fn(),
  saveSetupItem: vi.fn(),
  deleteSetupItem: vi.fn(),
  reorderSetupItems: vi.fn(),
  logFrontendError: vi.fn(),
}));
vi.mock("./api/client", async (orig) => {
  const actual = await orig<typeof import("./api/client")>();
  return { ...actual, api: mockApi };
});

import { App } from "./App";

const cards = demoCards();
const [first, second] = cards;
const decks: Deck[] = demoDecks.map((d) => ({ ...d, isDemo: true, createdAt: "", updatedAt: "" }));
const base = demoSnapshot();
const health = base.resources.find((r) => r.name === "Health")!;
const field = base.rules.zones.find((z) => z.role === "play" && !z.shared)!;
const deckZone = base.rules.zones.find((z) => z.role === "deck")!;
const blank: ScenarioData = { turn: 1, activePlayer: 0 };

let snap: SetupSnapshot;
const scenario = (data: ScenarioData): Scenario => ({ id: "sc-1", kind: "scenario", name: "Last stand", sortOrder: 0, isDemo: false, createdAt: "", updatedAt: "", data });
const saved = () => mockApi.saveSetupItem.mock.calls.at(-1)![1].data as ScenarioData;

beforeEach(() => {
  Object.values(mockApi).forEach((f) => f.mockReset());
  localStorage.clear();
  snap = demoSnapshot();
  mockApi.getAppInfo.mockResolvedValue(info);
  mockApi.getConfig.mockResolvedValue(config);
  mockApi.currentProject.mockResolvedValue(projectView);
  mockApi.getSetup.mockImplementation(async () => snap);
  mockApi.listCards.mockResolvedValue(cards);
  mockApi.listDecks.mockResolvedValue(decks);
  mockApi.checkDeck.mockResolvedValue({ valid: true, size: 15, minSize: 15, maxSize: 40, elements: [], rules: [], problems: [] });
  mockApi.customEffectReport.mockResolvedValue({ dependencies: [], warnings: [] });
  mockApi.testMatchView.mockResolvedValue(null);
  mockApi.listTestReplays.mockResolvedValue([]);
  mockApi.startTestMatch.mockRejectedValue(new Error("not needed here"));
  mockApi.logFrontendError.mockResolvedValue(undefined);
  mockApi.saveSetupItem.mockImplementation(async (_k: string, item: { id: string | null; name: string; data: ScenarioData }) => {
    const s = { ...scenario(item.data), id: item.id ?? "sc-new", name: item.name };
    snap = { ...snap, scenarios: [...snap.scenarios.filter((x) => x.id !== s.id), s] };
    return s;
  });
});

const open = (hash: string) => {
  window.location.hash = hash;
  render(<App />);
};

describe("a scenario's board", () => {
  const at = places(base).find((p) => p.player === 0 && p.zone.id === field.id)!;

  it("joins copies of a plain card, and leaves a changed one on its own", () => {
    let d = addCard(addCard(blank, first.id, field.id, 0), first.id, field.id, 0);
    expect(d.cards).toEqual([{ cardId: first.id, player: 0, zone: field.id, copies: 2 }]);
    d = addCard(setCard(d, 0, { tapped: true }), first.id, field.id, 0);
    expect(d.cards).toHaveLength(2);
    expect(addCard(d, first.id, field.id, 1).cards).toHaveLength(3);
  });

  it("attaches cards without circles and lets go of them when their card is removed", () => {
    let d = addCard(addCard(blank, first.id, field.id, 0), second.id, "hand", 1);
    d = attach(d, 1, 0);
    expect(cardsAt(d, at)).toEqual([0, 1]);
    // The first card cannot go on the one that is on it.
    expect(hostsFor(d, 0)).toEqual([]);
    d = removeCard(d, 0);
    expect(tidy(d).cards).toEqual([{ cardId: second.id, player: 0, zone: field.id }]);
  });

  it("reorders within a zone only", () => {
    let d = addCard(addCard(addCard(blank, first.id, field.id, 0), first.id, "hand", 0), second.id, field.id, 0);
    const r = shiftCard(d, 2, -1, at);
    expect(r.index).toBe(0);
    d = r.data;
    expect(d.cards!.map((c) => c.cardId)).toEqual([second.id, first.id, first.id]);
    expect(shiftCard(d, 0, -1, at).data).toBe(d);
  });

  it("keeps names that saved changes point at", () => {
    const d: ScenarioData = { ...blank, cards: [{ cardId: first.id, zone: field.id, key: 4 }, { cardId: second.id, zone: field.id, changes: [{ until: { type: "whileSourceIn", source: 4 } }] }] };
    expect(tidy(d).cards![0].key).toBe(4);
    expect(tidy({ ...d, cards: [d.cards![0]] }).cards![0].key).toBeUndefined();
  });

  it("finds a free name", () => {
    expect(uniqueName("Board", ["board", "Board 2"])).toBe("Board 3");
  });
});

describe("Scenarios screens", () => {
  it("creates a scenario, sets up its board and saves it", async () => {
    const user = userEvent.setup();
    open("#/scenarios");
    await user.click(await screen.findByRole("button", { name: "New scenario" }));
    await user.type(screen.getByLabelText("Name"), "Last stand");
    await user.click(screen.getByRole("button", { name: "Create and open" }));
    await screen.findByRole("heading", { name: "Last stand" });

    const zone = await screen.findByLabelText(`${field.name} of Player 1`);
    await user.click(within(zone).getByRole("button", { name: "Add cards" }));
    const picker = screen.getByRole("dialog");
    await user.type(within(picker).getByLabelText("Find a card"), first.name);
    const add = within(picker).getByRole("button", { name: `Add ${first.name}` });
    await user.click(add);
    await user.click(add);
    expect(within(picker).getByText(/2 cards here now/)).toBeInTheDocument();
    await user.click(within(picker).getByRole("button", { name: "Done" }));

    await user.click(within(zone).getByRole("button", { name: `${first.name} (2 copies)` }));
    const side = screen.getByLabelText("Selected card");
    await user.click(within(side).getByLabelText("Tapped"));
    await user.type(within(side).getByLabelText("New counter name"), "charge");
    await user.click(within(side).getByRole("button", { name: "Add" }));
    await user.type(screen.getByLabelText(`Player 2 ${health.name}`), "3");
    await user.click(screen.getByRole("button", { name: "Save" }));
    await screen.findByText("Saved.");
    expect(saved().cards).toEqual([{ cardId: first.id, player: 0, zone: field.id, copies: 2, tapped: true, counters: { charge: 1 } }]);
    expect(saved().players).toEqual([{}, { resources: { [health.id]: 3 } }]);
  });

  it("sets match states, and leaves the others to the rules", async () => {
    const user = userEvent.setup();
    const states = [
      { id: "weather", name: "Weather", values: [{ id: "sun", name: "Sun" }, { id: "rain", name: "Rain" }] },
      { id: "threat", name: "Threat", start: 2 },
    ];
    snap = { ...snap, rules: { ...snap.rules, states }, scenarios: [scenario(blank)] };
    open("#/scenarios/sc-1");
    await user.selectOptions(await screen.findByLabelText("Weather"), "Rain");
    expect(screen.getByLabelText("Threat")).toHaveAttribute("placeholder", "2");
    await user.click(screen.getByRole("button", { name: "Save" }));
    await screen.findByText("Saved.");
    expect(saved().states).toEqual({ weather: 1 });
  });

  it("puts a card on a space of the board", async () => {
    snap = { ...snap, rules: { ...snap.rules, board: { layout: "lanes", zone: field.id, columns: 2, rows: 1, names: ["North"] }, combat: { ...snap.rules.combat!, system: { attack: "a", health: "h", resource: health.id, taps: true, fightBack: true } as never } } };
    snap.scenarios = [scenario({ ...blank, cards: [{ cardId: first.id, player: 0, zone: field.id, place: { column: 0, row: 0, side: 0 } }, { cardId: second.id, player: 0, zone: field.id }] })];
    const user = userEvent.setup();
    open("#/scenarios/sc-1");
    const card = await screen.findByRole("button", { name: second.name });
    await user.click(card);
    const where = screen.getByLabelText("Stands on");
    expect(within(where).getByRole("option", { name: "North" })).toBeDisabled();
    await user.selectOptions(where, "Lane 2");
    await user.click(screen.getByLabelText("Came into play this turn"));
    expect(screen.getByRole("button", { name: second.name })).toHaveTextContent("Lane 2");
    await user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(mockApi.saveSetupItem).toHaveBeenCalled());
    expect(saved().cards![1]).toEqual({ cardId: second.id, player: 0, zone: field.id, place: { column: 1, row: 0, side: 0 }, justArrived: true });
  });

  it("asks before leaving with changes, and cleans up cards that are gone", async () => {
    const user = userEvent.setup();
    snap = { ...snap, scenarios: [scenario({ ...blank, cards: [{ cardId: "gone", zone: field.id }, { cardId: first.id, zone: field.id }] })] };
    open("#/scenarios/sc-1");
    await user.click(await screen.findByRole("button", { name: "Remove it" }));
    expect(screen.queryByText("Missing")).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Back" }));
    expect(screen.getByRole("dialog", { name: "Leave without saving?" })).toBeInTheDocument();
  });

  it("starts a test match from a scenario, asking only for the decks it leaves open", async () => {
    snap = { ...snap, scenarios: [scenario({ ...blank, players: [{ deckId: decks[0].id }], cards: [{ cardId: first.id, player: 1, zone: deckZone.id }] })] };
    open("#/bench?scenario=sc-1");
    await waitFor(() => expect(mockApi.startTestMatch).toHaveBeenCalled());
    expect(mockApi.startTestMatch.mock.calls[0][0]).toMatchObject({ scenario: "sc-1", decks: [[], []] });
  });

  it("shows the test bench setup when a deck still has to be picked", async () => {
    const user = userEvent.setup();
    snap = { ...snap, scenarios: [scenario({ ...blank, turn: 4, players: [{ deckId: decks[0].id }] })] };
    open("#/bench?scenario=sc-1");
    expect(await screen.findByText("Their deck comes from the scenario.")).toBeInTheDocument();
    expect(mockApi.startTestMatch).not.toHaveBeenCalled();
    expect(screen.getByLabelText("Start from")).toHaveValue("sc-1");
    expect(screen.getByText(/Turn 4, the start of Player 1's turn/)).toBeInTheDocument();
    await user.selectOptions(screen.getByLabelText("Player 2 deck"), decks[1].id);
    await user.click(screen.getByRole("button", { name: "Start match" }));
    await waitFor(() => expect(mockApi.startTestMatch).toHaveBeenCalled());
    expect(mockApi.startTestMatch.mock.calls[0][0].decks[1].length).toBeGreaterThan(0);
  });
});
