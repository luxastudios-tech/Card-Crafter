import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import demoDecks from "../../crates/cardforge-core/demo/decks.json";
import type { BenchView, Card, Deck, DeckReport, MatchCardView, MatchView } from "./api/types";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";
import { config, info, projectView } from "./test/fixtures";

const mockApi = vi.hoisted(() => ({
  getAppInfo: vi.fn(),
  getConfig: vi.fn(),
  currentProject: vi.fn(),
  getSetup: vi.fn(),
  listCards: vi.fn(),
  customEffectReport: vi.fn(),
  tableMatchView: vi.fn(),
  startTableMatch: vi.fn(),
  tableMatchCommand: vi.fn(),
  restartTableMatch: vi.fn(),
  endTableMatch: vi.fn(),
  listDecks: vi.fn(),
  checkDeck: vi.fn(),
  logFrontendError: vi.fn(),
}));
vi.mock("./api/client", async (orig) => {
  const actual = await orig<typeof import("./api/client")>();
  return { ...actual, api: mockApi };
});

import { App } from "./App";
import { themeStyle, zoneArea, zoneDisplay } from "./routes/GameTable";

const snap = demoSnapshot();
const cards = demoCards();
const byName = (n: string): Card => cards.find((c) => c.name === n)!;

function inst(instance: number, name: string, owner: number): MatchCardView {
  const c = byName(name);
  return {
    instance,
    cardId: c.id,
    name,
    cardTypeId: c.cardTypeId,
    owner,
    controller: owner,
    values: c.values,
    changed: [],
    keywords: [],
    counters: {},
    attachedTo: null,
    token: false,
    tapped: false,
    faceDown: false,
    hidden: false,
    activated: c.cardTypeId === snap.cardTypes[0].id ? [{ id: "atk", name: "Attack the player", oncePerTurn: false, usedThisTurn: false, speed: "normal", fromFaceDown: false }] : [],
  };
}

function matchView(patch: Partial<MatchView> = {}): MatchView {
  const zone = (zone: string, name: string, role: MatchView["zones"][number]["role"], owner: number, list: MatchCardView[] | null, count = list?.length ?? 0) => ({
    zone,
    name,
    role,
    owner,
    visibility: role === "deck" ? ("hidden" as const) : role === "hand" ? ("owner" as const) : ("public" as const),
    count,
    cards: list,
  });
  return {
    viewer: { type: "developer" },
    turn: 1,
    activePlayer: 0,
    firstPlayer: 0,
    phase: { id: "main", name: "Main", index: 2 },
    status: { type: "playing" },
    developerMode: true,
    players: [0, 1].map((index) => ({
      index,
      resources: snap.resources.map((r) => ({ id: r.id, name: r.name, value: r.name === "Health" ? 20 : 2 })),
      pools: [],
      outcome: null,
    })),
    zones: [
      zone("deck", "Deck", "deck", 0, null, 10),
      zone("hand", "Hand", "hand", 0, [inst(1, "Fireball", 0), inst(2, "Ember Scout", 0)]),
      zone("field", "Field", "play", 0, [inst(3, "Spark Archer", 0)]),
      zone("discard", "Discard pile", "discard", 0, []),
      zone("deck", "Deck", "deck", 1, null, 10),
      zone("hand", "Hand", "hand", 1, [inst(4, "Moss Golem", 1)]),
      zone("field", "Field", "play", 1, [inst(5, "Tide Warden", 1), inst(6, "Moss Golem", 1)]),
      zone("discard", "Discard pile", "discard", 1, []),
    ],
    stack: [],
    choice: null,
    responses: false,
    priority: null,
    log: [{ seq: 1, turn: 1, text: "Player 1 played Ember Scout." }],
    ...patch,
  };
}

const decks: Deck[] = demoDecks.map((d) => ({ ...d, isDemo: true, createdAt: "", updatedAt: "" }));
const goodReport: DeckReport = { valid: true, size: 15, minSize: 15, maxSize: 40, elements: [], rules: [], problems: [] };

const bench = (view: MatchView, error?: string): BenchView => ({ view, seed: 42, decks: [[], []], commands: 0, error, toAct: view.choice ? view.choice.player : view.priority ? view.priority.player : view.activePlayer });

beforeEach(() => {
  Object.values(mockApi).forEach((f) => f.mockReset());
  localStorage.clear();
  mockApi.getAppInfo.mockResolvedValue(info);
  mockApi.getConfig.mockResolvedValue(config);
  mockApi.currentProject.mockResolvedValue(projectView);
  mockApi.getSetup.mockResolvedValue(snap);
  mockApi.listCards.mockResolvedValue(cards);
  mockApi.customEffectReport.mockResolvedValue({ dependencies: [], warnings: [] });
  mockApi.tableMatchView.mockResolvedValue(null);
  mockApi.listDecks.mockResolvedValue(decks);
  mockApi.checkDeck.mockResolvedValue(goodReport);
  mockApi.logFrontendError.mockResolvedValue(undefined);
});

function go() {
  window.location.hash = "#/game";
  render(<App />);
}

/** A hotseat view as `player` sees it: the other hand is hidden. */
function seen(player: number, patch: Partial<MatchView> = {}): MatchView {
  const v = matchView({ viewer: { type: "player", player }, developerMode: false, ...patch });
  return { ...v, zones: v.zones.map((z) => (z.role === "hand" && z.owner !== player ? { ...z, cards: null } : z)) };
}

describe("game table setup", () => {
  it("starts a hotseat match with the rules enforced", async () => {
    const user = userEvent.setup();
    mockApi.startTableMatch.mockResolvedValue(bench(seen(0)));
    go();
    await screen.findByLabelText("Player 1 setup");
    expect(screen.getByRole("button", { name: "Two players, one device" })).toHaveAttribute("aria-pressed", "true");
    // Seeds and rule-breaking decks are for developer testing only.
    expect(screen.queryByLabelText("Seed")).toBeNull();
    await user.selectOptions(screen.getByLabelText("Player 1 deck"), decks[0].id);
    await user.selectOptions(screen.getByLabelText("Player 2 deck"), decks[2].id);
    await user.click(screen.getByRole("button", { name: "Start match" }));
    await waitFor(() => expect(mockApi.startTableMatch).toHaveBeenCalled());
    const [setup, viewer] = mockApi.startTableMatch.mock.lastCall!;
    expect(setup.developer).toBe(false);
    expect(setup.decks[0]).toHaveLength(15);
    expect(viewer).toEqual({ type: "player", player: 0 });
    expect(await screen.findByLabelText("Player 1's side")).toBeInTheDocument();
    expect(JSON.parse(localStorage.getItem("table-setup:p1")!).mode).toBe("hotseat");
  });

  it("starts a developer test match", async () => {
    const user = userEvent.setup();
    mockApi.startTableMatch.mockResolvedValue(bench(matchView()));
    go();
    await screen.findByLabelText("Player 1 setup");
    await user.click(screen.getByRole("button", { name: "Developer testing" }));
    await user.selectOptions(screen.getByLabelText("Player 1 deck"), decks[0].id);
    await user.selectOptions(screen.getByLabelText("Player 2 deck"), decks[2].id);
    await user.type(screen.getByLabelText("Seed"), "7");
    await user.click(screen.getByRole("button", { name: "Start match" }));
    await waitFor(() => expect(mockApi.startTableMatch).toHaveBeenCalled());
    expect(mockApi.startTableMatch.mock.lastCall![0]).toMatchObject({ developer: true, seed: 7 });
    expect(await screen.findByRole("group", { name: "Developer testing" })).toBeInTheDocument();
  });
});

/** Take the device: a running match opens on the hand-over screen. */
async function takeDevice(user: ReturnType<typeof userEvent.setup>, player = 1) {
  await user.click(await screen.findByRole("button", { name: `I'm Player ${player}, show my cards` }));
}

describe("game table match", () => {
  it("puts the acting player at the bottom and hides the other hand", async () => {
    const user = userEvent.setup();
    mockApi.tableMatchView.mockResolvedValue(bench(seen(0)));
    go();
    await takeDevice(user);
    const mine = await screen.findByLabelText("Player 1's side");
    const theirs = screen.getByLabelText("Player 2's side");
    expect(within(mine).getByRole("button", { name: "Fireball (#1)" })).toBeInTheDocument();
    expect(within(theirs).queryByRole("button", { name: /Moss Golem \(#4\)/ })).toBeNull();
    expect(within(theirs).getByLabelText("1 face-down cards")).toBeInTheDocument();
    expect(within(theirs).getByRole("button", { name: "Tide Warden (#5)" })).toBeInTheDocument();
    // The opponent's side is drawn first (top of the table).
    expect(theirs.compareDocumentPosition(mine) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(screen.getByRole("listitem", { current: "step" })).toHaveTextContent("Main");
  });

  it("asks to pass the device before showing the other player's cards", async () => {
    const user = userEvent.setup();
    mockApi.tableMatchView.mockImplementation(async (viewer: { type: string; player: number }) => bench(seen(viewer.player, { activePlayer: 1 })));
    go();
    const dialog = await screen.findByRole("dialog", { name: "Pass the device" });
    expect(within(dialog).getByText("Pass the device to Player 2")).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "I'm Player 2, show my cards" }));
    const mine = await screen.findByLabelText("Player 2's side");
    expect(within(mine).getByRole("button", { name: "Moss Golem (#4)" })).toBeInTheDocument();
    expect(mockApi.tableMatchView).toHaveBeenLastCalledWith({ type: "player", player: 1 });
  });

  it("hands over after the turn ends", async () => {
    const user = userEvent.setup();
    mockApi.tableMatchView.mockResolvedValue(bench(seen(0)));
    mockApi.tableMatchCommand.mockResolvedValue(bench(seen(0, { activePlayer: 1, turn: 2 })));
    go();
    await takeDevice(user);
    await user.click(await screen.findByRole("button", { name: "End turn" }));
    expect(mockApi.tableMatchCommand).toHaveBeenCalledWith(0, { type: "endTurn" }, { type: "player", player: 0 });
    expect(await screen.findByText("Pass the device to Player 2")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Fireball (#1)" })).toBeNull();
  });

  it("plays a card dragged from the hand onto a play zone", async () => {
    mockApi.tableMatchView.mockResolvedValue(bench(seen(0)));
    mockApi.tableMatchCommand.mockResolvedValue(bench(seen(0)));
    go();
    await takeDevice(userEvent.setup());
    const card = await screen.findByRole("button", { name: "Ember Scout (#2)" });
    const field = screen.getByLabelText("Field of Player 1");
    const data = new Map<string, string>();
    const dataTransfer = { setData: (k: string, v: string) => data.set(k, v), getData: (k: string) => data.get(k) ?? "", effectAllowed: "" };
    fireEvent.dragStart(card, { dataTransfer });
    await waitFor(() => expect(field).toHaveClass("droppable"));
    // The other player's zones do not take it.
    expect(screen.getByLabelText("Field of Player 2")).not.toHaveClass("droppable");
    fireEvent.dragOver(field, { dataTransfer });
    fireEvent.drop(field, { dataTransfer });
    await waitFor(() => expect(mockApi.tableMatchCommand).toHaveBeenCalledWith(0, { type: "playCard", instance: 2, zone: "field", payment: [] }, { type: "player", player: 0 }));
  });

  it("uses the card back and look from the rules", async () => {
    const themed = { ...snap, rules: { ...snap.rules, table: { cardBackAssetId: "back1", zones: { field: { display: "fan" as const } }, theme: { backgroundColor: "#203040", fontFamily: "Georgia" } } } };
    mockApi.getSetup.mockResolvedValue(themed);
    mockApi.tableMatchView.mockResolvedValue(bench(seen(0)));
    go();
    await takeDevice(userEvent.setup());
    const theirs = await screen.findByLabelText("Player 2's side");
    expect(within(theirs).getAllByRole("img", { name: "Card back" })[0]).toHaveAttribute("src", expect.stringContaining("back1"));
    expect(screen.getByLabelText("Field of Player 1")).toHaveClass("display-fan");
    const table = theirs.closest(".game-table") as HTMLElement;
    expect(table.style.getPropertyValue("--table-bg")).toBe("#203040");
  });
});

describe("table layout rules", () => {
  it("places zones by role unless the rules say otherwise", () => {
    expect(zoneArea({ zone: "hand", role: "hand" }, undefined)).toBe("edge");
    expect(zoneArea({ zone: "deck", role: "deck" }, undefined)).toBe("side");
    expect(zoneArea({ zone: "field", role: "play" }, undefined)).toBe("main");
    expect(zoneArea({ zone: "deck", role: "deck" }, { zones: { deck: { area: "main" } } })).toBe("main");
    expect(zoneDisplay({ zone: "hand", role: "hand" }, undefined)).toBe("fan");
    expect(zoneDisplay({ zone: "grave", role: "discard" }, undefined)).toBe("pile");
    expect(zoneDisplay({ zone: "field", role: "play" }, { zones: { field: { area: "auto", display: "auto" } } })).toBe("row");
  });

  it("turns a theme into style variables", () => {
    const s = themeStyle({ theme: { backgroundAssetId: "bg", backgroundFit: "tile", accentColor: "#ff0000" } }) as Record<string, string>;
    expect(s["--table-bg-image"]).toContain("bg");
    expect(s["--table-bg-repeat"]).toBe("repeat");
    expect(s["--table-accent"]).toBe("#ff0000");
    expect(themeStyle(undefined)).toEqual({});
  });
});
