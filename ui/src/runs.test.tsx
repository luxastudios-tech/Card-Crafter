import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { GameRules, SetupSnapshot } from "./api/types";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";
import { config, info, projectView } from "./test/fixtures";

const mockApi = vi.hoisted(() => ({
  getAppInfo: vi.fn(),
  getConfig: vi.fn(),
  currentProject: vi.fn(),
  getSetup: vi.fn(),
  listCards: vi.fn(),
  listAssets: vi.fn(),
  listDecks: vi.fn(),
  saveRules: vi.fn(),
  testRun: vi.fn(),
  testRunFight: vi.fn(),
  logFrontendError: vi.fn(),
}));
const mockPlayer = vi.hoisted(() => ({ runs: vi.fn(), runStep: vi.fn(), startRunMatch: vi.fn() }));
vi.mock("./api/client", async (orig) => ({ ...(await orig<typeof import("./api/client")>()), api: mockApi }));
vi.mock("./player/api", async (orig) => ({ ...(await orig<typeof import("./player/api")>()), playerApi: mockPlayer }));
vi.mock("./routes/GameTable", async (orig) => ({ ...(await orig<typeof import("./routes/GameTable")>()), PlayTable: () => <p>The table</p> }));

import { App } from "./App";
import { PlayerRuns } from "./player/PlayerRuns";
import { bonusText, foesOf, newRun, runProblems, tidyRun } from "./runs/model";
import type { CurrentView, Run, RunsView } from "./runs/types";

const cards = demoCards();
const card = cards[0];
const health = demoSnapshot().resources.find((r) => r.name === "Health")!;
const decks = [
  { id: "d1", name: "Pirate crew", description: "", cards: [{ cardId: card.id, count: 2 }], kind: "primary" },
  { id: "d2", name: "Sailors", description: "", cards: [], kind: "primary" },
];
const gauntlet: Run = {
  id: "g",
  name: "The Gauntlet",
  fights: 3,
  starters: ["d2"],
  foes: [{ deck: "d1", to: 2 }, { deck: "d1", from: 3, boss: true, name: "The Warden" }],
  cards: [{ cardId: card.id }],
  cardOffers: 3,
  upgrades: [{ id: "heart", name: "Big heart", bonus: { start: { [health.id]: 5 }, startCards: 1 } }],
  upgradeOffers: 1,
  minCards: 10,
  carry: { resource: health.id, afterWin: 0, restEvery: 2, rest: 50 },
  prizes: [{ wins: 1, rewards: [{ type: "title", title: "Brave" }] }],
};
const now = (more: Partial<CurrentView> = {}): CurrentView => ({ run: "g", wins: 1, deck: [{ cardId: card.id, count: 2 }], leader: null, upgrades: [], kept: { resource: health.id, left: 12, full: 20 }, foe: "Pirate crew", boss: false, offer: null, canRemove: true, fighting: false, ...more });
const runs = (more: Partial<RunsView> = {}): RunsView => ({ current: null, ended: null, got: [], results: [], best: {}, money: [], starters: [{ id: "d2", name: "Sailors", cards: [] }], ...more });
let stored: SetupSnapshot;

beforeEach(() => {
  vi.clearAllMocks();
  localStorage.clear();
  window.location.hash = "";
  stored = demoSnapshot();
  mockApi.getAppInfo.mockResolvedValue(info);
  mockApi.getConfig.mockResolvedValue(config);
  mockApi.currentProject.mockResolvedValue(projectView);
  mockApi.getSetup.mockImplementation(() => Promise.resolve(stored));
  mockApi.listCards.mockResolvedValue(cards);
  mockApi.listAssets.mockResolvedValue([]);
  mockApi.listDecks.mockResolvedValue(decks);
  mockApi.saveRules.mockImplementation((r: GameRules) => {
    stored = { ...stored, rules: r };
    return Promise.resolve(r);
  });
});

describe("run helpers", () => {
  it("lets bosses go first and names what is missing", () => {
    expect(foesOf(gauntlet, 1).map((f) => f.deck)).toEqual(["d1"]);
    expect(foesOf({ ...gauntlet, foes: [{ deck: "d1" }, { deck: "d2", boss: true, from: 3 }] }, 3)).toEqual([{ deck: "d2", boss: true, from: 3 }]);
    expect(runProblems(gauntlet, new Set(["d1", "d2"]))).toEqual([]);
    expect(runProblems({ ...gauntlet, foes: [{ deck: "d1", to: 1 }], starters: [] }, new Set(["d1"]))).toEqual(["Choose at least one deck to start with.", "Nobody turns up in fight 2, 3."]);
  });

  it("starts with Health carrying over, and saves only what differs", () => {
    const r = newRun(1, demoSnapshot());
    expect(r.carry?.resource).toBe(health.id);
    const t = tidyRun({ ...gauntlet, canRemove: true, description: "", foes: [{ deck: "d1", easy: false, name: " " }], cards: [{ cardId: "a", weight: 1 }, { cardId: "b", weight: 3 }], upgrades: [{ id: "u", name: " Two ", bonus: { start: { x: 0 }, startCards: 0 }, limit: 1 }], prizes: [{ wins: 9, rewards: [{ type: "title", title: "A" }] }, { wins: 1, rewards: [] }] });
    expect(t.foes).toEqual([{ deck: "d1" }]);
    expect(t.cards).toEqual([{ cardId: "a" }, { cardId: "b", weight: 3 }]);
    expect(t.upgrades).toEqual([{ id: "u", name: "Two" }]);
    expect(t.prizes).toEqual([{ wins: 3, rewards: [{ type: "title", title: "A" }] }]);
    expect("canRemove" in t || "description" in t).toBe(false);
    expect(tidyRun({ ...gauntlet, canRemove: false }).canRemove).toBe(false);
    expect(bonusText(gauntlet.upgrades![0].bonus, demoSnapshot())).toBe("+5 Health at the start, 1 extra card at the start");
  });
});

describe("the studio", () => {
  it("builds a run and tests what was saved", async () => {
    const user = userEvent.setup();
    window.location.hash = "#/campaigns";
    render(<App />);
    await user.click(await screen.findByRole("button", { name: "Make the first run" }));
    await user.selectOptions(screen.getByLabelText("Add a deck to start with"), "d2");
    await user.click(screen.getByRole("button", { name: "Add an opponent" }));
    await user.selectOptions(within(screen.getByRole("group", { name: "Opponent 1" })).getByLabelText("Its deck"), "d1");
    await user.click(screen.getByRole("button", { name: "Add a boss for the last fight" }));
    await user.selectOptions(within(screen.getByRole("group", { name: "Opponent 2" })).getByLabelText("Its deck"), "d1");
    await user.selectOptions(screen.getByLabelText("Add a card"), card.id);
    await user.click(screen.getByRole("button", { name: "Add an upgrade" }));
    await user.type(screen.getByLabelText("Health at the start"), "5");
    await user.click(screen.getByRole("button", { name: "Add a prize" }));
    expect(screen.queryByText(/Nobody turns up|Choose at least/)).toBeNull();
    mockApi.testRun.mockResolvedValue({ run: { run: "x", wins: 0 }, current: now({ wins: 0, run: "x" }), ended: null, got: [] });
    await user.click(screen.getByRole("button", { name: "Test" }));
    await user.click(await screen.findByRole("button", { name: "Save and test" }));
    await user.click(await screen.findByRole("button", { name: /Sailors/ }));
    const saved = (mockApi.saveRules.mock.calls[0][0] as GameRules).campaigns!.runs![0];
    expect(saved).toMatchObject({ starters: ["d2"], foes: [{ deck: "d1" }, { deck: "d1", boss: true, from: 8 }], cards: [{ cardId: card.id }], upgrades: [{ bonus: { start: { [health.id]: 5 } } }] });
    expect(saved.prizes).toBeUndefined();
    expect(mockApi.testRun).toHaveBeenCalledWith(saved.id, null, { type: "start", starter: 0 }, 0);
    expect(await screen.findByRole("button", { name: "Fight" })).toBeInTheDocument();
  });
});

describe("Homebrew Player", () => {
  const show = () => render(<PlayerRuns gameId="g1" gameName="Game" afterMatch={async () => null} />);
  beforeEach(() => {
    stored = { ...stored, rules: { ...stored.rules, campaigns: { runs: [gauntlet] } } };
  });

  it("sets out, takes an upgrade and fights", async () => {
    const user = userEvent.setup();
    mockPlayer.runs.mockResolvedValue(runs());
    show();
    mockPlayer.runStep.mockResolvedValueOnce(runs({ current: now({ offer: { cards: [card.id], upgrades: ["heart"], healed: 4, rested: true } }) }));
    await user.click(await screen.findByRole("button", { name: /Sailors/ }));
    expect(mockPlayer.runStep).toHaveBeenCalledWith("g", { type: "start", starter: 0 });
    expect(await screen.findByText("You get back 4 Health.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: `Take ${card.name}` })).toBeEnabled();

    // Look at the deck to remove a card, then think again.
    await user.click(screen.getByRole("button", { name: "Remove a card instead" }));
    expect(screen.getByRole("button", { name: `Remove one ${card.name}` })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Back" }));
    mockPlayer.runStep.mockResolvedValueOnce(runs({ current: now({ upgrades: ["heart"] }) }));
    await user.click(screen.getByRole("button", { name: "Take the upgrade Big heart" }));
    expect(within(await screen.findByRole("list", { name: "Your upgrades" })).getByText(/Big heart/)).toBeInTheDocument();
    expect(screen.getByText("Health: 12 of 20")).toBeInTheDocument();
    mockPlayer.startRunMatch.mockResolvedValue({});
    await user.click(screen.getByRole("button", { name: "Fight" }));
    expect(await screen.findByText("The table")).toBeInTheDocument();

    // Back from the table, the run was lost there.
    mockPlayer.runs.mockResolvedValue(runs({ results: [{ run: "g", name: "The Gauntlet", wins: 1, fights: 3, at: "" }], best: { g: 1 } }));
    await user.click(screen.getByRole("button", { name: "← The Gauntlet" }));
    expect(await screen.findByText("The run is over")).toBeInTheDocument();
    expect(screen.getByText(/Brave/)).toBeInTheDocument();
  });

  it("asks before giving up, and lists several runs", async () => {
    const user = userEvent.setup();
    stored.rules.campaigns!.runs!.push({ ...gauntlet, id: "h", name: "The Tower" });
    mockPlayer.runs.mockResolvedValue(runs({ best: { g: 3 } }));
    const { unmount } = show();
    const list = await screen.findByRole("list", { name: "Runs" });
    expect(within(list).getByText("Finished")).toBeInTheDocument();
    await user.click(within(list).getByRole("button", { name: "Open The Tower" }));
    expect(screen.getByRole("region", { name: "The Tower" })).toBeInTheDocument();
    unmount();

    mockPlayer.runs.mockResolvedValue(runs({ current: now() }));
    show();
    await user.click(await screen.findByRole("button", { name: "Give up" }));
    mockPlayer.runStep.mockResolvedValue(runs({ ended: { run: "g", name: "The Gauntlet", wins: 1, fights: 3, at: "" }, got: [], results: [{ run: "g", name: "The Gauntlet", wins: 1, fights: 3, at: "" }] }));
    await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Give up" }));
    await waitFor(() => expect(mockPlayer.runStep).toHaveBeenCalledWith("g", { type: "giveUp" }));
    expect(await screen.findByText("1 of 3 fights won.")).toBeInTheDocument();
  });
});
