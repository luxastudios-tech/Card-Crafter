import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router-dom";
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
  savedTableMatch: vi.fn(),
  resumeTableMatch: vi.fn(),
  discardSavedTableMatch: vi.fn(),
  startTableMatch: vi.fn(),
  tableMatchCommand: vi.fn(),
  tableAiStep: vi.fn(),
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
import { fitCards } from "./table/RealmsTable";
import { PlayTable, themeStyle, zoneArea, zoneDisplay } from "./routes/GameTable";
import type { Look } from "./progression/goalTypes";
import type { MatchConnection } from "./table/connection";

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
    version: 0,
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
  mockApi.savedTableMatch.mockResolvedValue(null);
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
  const mine = v.activePlayer === player;
  const actions = { play: mine ? [{ instance: player === 0 ? 2 : 4, zones: ["field"] }] : [], activate: [], pass: false, nextPhase: mine, endTurn: mine, choose: false, concede: true };
  return { ...v, actions, zones: v.zones.map((z) => (z.role === "hand" && z.owner !== player ? { ...z, cards: null } : z)) };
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
    expect(setup.decks[0]).toHaveLength(75);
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

describe("game table online-ready behavior", () => {
  it("names the seats and can always ask before skipping responses", async () => {
    const user = userEvent.setup();
    mockApi.startTableMatch.mockResolvedValue(bench(seen(0)));
    go();
    await screen.findByLabelText("Player 1 setup");
    await user.selectOptions(screen.getByLabelText("Player 1 deck"), decks[0].id);
    await user.selectOptions(screen.getByLabelText("Player 2 deck"), decks[2].id);
    await user.type(screen.getByLabelText("Player 1 name"), "Ana");
    await user.click(screen.getByLabelText("Always ask before skipping a response"));
    await user.click(screen.getByRole("button", { name: "Start match" }));
    await waitFor(() => expect(mockApi.startTableMatch).toHaveBeenCalled());
    expect(mockApi.startTableMatch.mock.lastCall![0]).toMatchObject({ alwaysAsk: true, seats: [{ name: "Ana" }, { name: "" }] });
  });

  it("offers to resume a saved match", async () => {
    const user = userEvent.setup();
    mockApi.savedTableMatch.mockResolvedValue(7);
    mockApi.resumeTableMatch.mockResolvedValue(bench(seen(0)));
    go();
    expect(await screen.findByText(/A match in progress was saved \(7 actions\)/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Resume it" }));
    // A resumed hotseat match starts behind the hand-over screen.
    expect(await screen.findByRole("dialog", { name: "Pass the device" })).toBeInTheDocument();
    expect(mockApi.resumeTableMatch).toHaveBeenCalled();
  });

  it("enables only what the engine says the player may do", async () => {
    const user = userEvent.setup();
    const v = seen(0);
    mockApi.tableMatchView.mockResolvedValue(bench({ ...v, actions: { ...v.actions!, endTurn: false, play: [] } }));
    go();
    await user.click(await screen.findByRole("button", { name: "I'm Player 1, show my cards" }));
    expect(await screen.findByRole("button", { name: "End turn" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Next phase" })).toBeEnabled();
    expect(screen.getByRole("button", { name: "Ember Scout (#2)" })).toHaveAttribute("draggable", "false");
  });
});

describe("an online match at the table", () => {
  it("shows every player's own picture, outline and sleeves, on every kind of table", async () => {
    const looks = [
      { id: "ring", name: "Ring", kind: "outline", color: "#ffcc00" },
      { id: "red", name: "Red", kind: "sleeve", color: "#ff0000" },
    ] as Look[];
    const v = seen(0);
    const view = { ...v, players: v.players.map((p) => (p.index === 1 ? { ...p, name: "Ben", style: { sleeve: "red" } } : p)) };
    const live = bench(view);
    const conn = { view: () => Promise.resolve(live) } as unknown as MatchConnection;
    const faces = [{ avatarCardId: byName("Fireball").id }, { avatarAssetId: "hero", outlineId: "ring" }];
    for (const mode of ["realms", undefined] as const) {
      const rules = { ...snap.rules, progression: { looks }, table: { ...snap.rules.table, mode } } as typeof snap.rules;
      mockApi.getSetup.mockResolvedValue({ ...snap, rules });
      const { container, unmount } = render(
        <MemoryRouter>
          <PlayTable projectId="p" player online={{ seat: 0, conn, live, faces }} />
        </MemoryRouter>,
      );
      await screen.findByText("Ben");
      const heads = [...container.querySelectorAll<HTMLElement>(".table-side-head")];
      const [me, ben] = [0, 1].map((p) => heads.find((h) => h.dataset.player === String(p))!);
      expect(ben.querySelector("img.front-avatar")).toHaveAttribute("src", expect.stringContaining("hero"));
      expect(ben.querySelector(".outline-art")).not.toBeNull();
      expect(me.querySelector(".front-avatar-card")).not.toBeNull();
      expect(me.querySelector(".outline-art")).toBeNull();
      // Ben's hand and deck are in Ben's sleeves, the player's own are not.
      const backs = (owner: number) => [...container.querySelectorAll<HTMLElement>(`[data-owner="${owner}"] .table-back`)];
      expect(backs(1).length).toBeGreaterThan(1);
      expect(backs(1).every((b) => b.style.getPropertyValue("--sleeve") === "#ff0000")).toBe(true);
      expect(backs(0).some((b) => b.classList.contains("sleeved"))).toBe(false);
      unmount();
    }
  });
});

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
    expect(mockApi.tableMatchCommand).toHaveBeenCalledWith(0, { type: "endTurn" }, { type: "player", player: 0 }, 0);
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
    // jsdom has no layout: the pointer is "over" whatever this returns.
    let under: Element = card;
    document.elementFromPoint = () => under;
    fireEvent.pointerDown(card, { pointerId: 1, pointerType: "touch", clientX: 10, clientY: 10 });
    // A tiny move is still a click, not a drag.
    fireEvent.pointerMove(window, { pointerId: 1, clientX: 12, clientY: 11 });
    expect(field).not.toHaveClass("droppable");
    fireEvent.pointerMove(window, { pointerId: 1, clientX: 60, clientY: 80 });
    await waitFor(() => expect(field).toHaveClass("droppable"));
    // The other player's zones do not take it.
    expect(screen.getByLabelText("Field of Player 2")).not.toHaveClass("droppable");
    under = field;
    fireEvent.pointerMove(window, { pointerId: 1, clientX: 100, clientY: 200 });
    await waitFor(() => expect(field).toHaveClass("over"));
    fireEvent.pointerUp(window, { pointerId: 1, clientX: 100, clientY: 200 });
    await waitFor(() => expect(mockApi.tableMatchCommand).toHaveBeenCalledWith(0, { type: "playCard", instance: 2, zone: "field", payment: [] }, { type: "player", player: 0 }, 0));
  });

  it("asks for the card to go on and the cards to pay with before playing a dropped card", async () => {
    const user = userEvent.setup();
    const v = seen(0);
    const view = { ...v, actions: { ...v.actions!, play: [{ instance: 2, zones: ["field"], onto: [3], payWith: [1], materials: false }] } };
    mockApi.tableMatchView.mockResolvedValue(bench(view));
    mockApi.tableMatchCommand.mockResolvedValue(bench(view));
    go();
    await takeDevice(user);
    const card = await screen.findByRole("button", { name: "Ember Scout (#2)" });
    const field = screen.getByLabelText("Field of Player 1");
    let under: Element = card;
    document.elementFromPoint = () => under;
    fireEvent.pointerDown(card, { pointerId: 4, pointerType: "touch", clientX: 10, clientY: 10 });
    fireEvent.pointerMove(window, { pointerId: 4, clientX: 60, clientY: 80 });
    await waitFor(() => expect(field).toHaveClass("droppable"));
    under = field;
    fireEvent.pointerMove(window, { pointerId: 4, clientX: 100, clientY: 200 });
    fireEvent.pointerUp(window, { pointerId: 4, clientX: 100, clientY: 200 });
    const dialog = await screen.findByRole("dialog", { name: "Play Ember Scout" });
    expect(mockApi.tableMatchCommand).not.toHaveBeenCalled();
    // The only card it can go on is picked already; payment still has to be picked.
    const play = within(dialog).getByRole("button", { name: "Play" });
    expect(play).toBeDisabled();
    await user.click(within(dialog).getByLabelText("Pay with Fireball (#1)"));
    await user.click(play);
    await waitFor(() => expect(mockApi.tableMatchCommand).toHaveBeenCalledWith(0, { type: "playCard", instance: 2, zone: "field", onto: 3, payment: [1] }, { type: "player", player: 0 }, 0));
  });

  it("cancels a drag with Escape or when dropped outside a zone", async () => {
    mockApi.tableMatchView.mockResolvedValue(bench(seen(0)));
    go();
    await takeDevice(userEvent.setup());
    const card = await screen.findByRole("button", { name: "Ember Scout (#2)" });
    const field = screen.getByLabelText("Field of Player 1");
    document.elementFromPoint = () => document.body;
    fireEvent.pointerDown(card, { pointerId: 2, pointerType: "mouse", button: 0, clientX: 10, clientY: 10 });
    fireEvent.pointerMove(window, { pointerId: 2, clientX: 80, clientY: 90 });
    await waitFor(() => expect(field).toHaveClass("droppable"));
    fireEvent.pointerUp(window, { pointerId: 2, clientX: 80, clientY: 90 });
    await waitFor(() => expect(field).not.toHaveClass("droppable"));
    fireEvent.pointerDown(card, { pointerId: 3, pointerType: "mouse", button: 0, clientX: 10, clientY: 10 });
    fireEvent.pointerMove(window, { pointerId: 3, clientX: 80, clientY: 90 });
    await waitFor(() => expect(field).toHaveClass("droppable"));
    fireEvent.keyDown(window, { key: "Escape" });
    await waitFor(() => expect(field).not.toHaveClass("droppable"));
    expect(mockApi.tableMatchCommand).not.toHaveBeenCalled();
  });

  it("shows a person's choice in the middle of the screen, with no way to put it aside", async () => {
    const choice = { player: 1, prompt: "Block with one of your untapped Units?", options: [{ type: "label" as const, index: 0, label: "Yes" }, { type: "label" as const, index: 1, label: "No" }], min: 1, max: 1 };
    mockApi.tableMatchView.mockResolvedValue(bench(matchView({ choice })));
    go();
    const popup = await screen.findByRole("dialog", { name: "Choice" });
    expect(within(popup).getByText(/Block with one of your untapped Units/)).toBeInTheDocument();
    expect(popup).toHaveClass("decision-overlay");
    expect(popup.closest(".table-panel")).toBeNull();
    expect(within(popup).queryByRole("button", { name: "Show in the side panel instead" })).toBeNull();
    expect(within(popup).getByRole("timer", { name: "Time left to decide" })).toHaveTextContent("5s");
  });

  it("keeps choices in the middle when pop-ups are off", async () => {
    mockApi.getSetup.mockResolvedValue({ ...snap, rules: { ...snap.rules, table: { ...snap.rules.table, centerPopups: undefined } } });
    const choice = { player: 0, prompt: "Pick one", options: [{ type: "label" as const, index: 0, label: "Yes" }], min: 1, max: 1 };
    mockApi.tableMatchView.mockResolvedValue(bench(matchView({ choice })));
    go();
    const region = await screen.findByRole("region", { name: "Choice" });
    expect(region.closest(".decision-overlay")).not.toBeNull();
    expect(region.closest(".table-panel")).toBeNull();
  });

  it("answers for a player who runs out of time, and the timer can be switched off", async () => {
    mockApi.getSetup.mockResolvedValue({ ...snap, rules: { ...snap.rules, turn: { ...snap.rules.turn, decisionSeconds: 1 } } });
    const choice = { player: 0, prompt: "Pick one", options: [{ type: "label" as const, index: 0, label: "Yes" }, { type: "label" as const, index: 1, label: "No" }], min: 1, max: 1 };
    mockApi.tableMatchView.mockResolvedValue(bench(matchView({ choice })));
    mockApi.tableMatchCommand.mockResolvedValue(bench(matchView()));
    go();
    const popup = await screen.findByRole("dialog", { name: "Choice" });
    expect(within(popup).getByRole("timer")).toHaveTextContent("1s");
    await waitFor(() => expect(mockApi.tableMatchCommand).toHaveBeenCalledWith(0, { type: "timeOut" }, { type: "player", player: 0 }, 0), { timeout: 3000 });
    expect(mockApi.tableMatchCommand).toHaveBeenCalledTimes(1);
  });

  it("has no timer when the rules give decisions no time limit", async () => {
    mockApi.getSetup.mockResolvedValue({ ...snap, rules: { ...snap.rules, turn: { ...snap.rules.turn, decisionSeconds: 0 } } });
    const choice = { player: 0, prompt: "Pick one", options: [{ type: "label" as const, index: 0, label: "Yes" }], min: 1, max: 1 };
    mockApi.tableMatchView.mockResolvedValue(bench(matchView({ choice })));
    go();
    const popup = await screen.findByRole("dialog", { name: "Choice" });
    expect(within(popup).queryByRole("timer")).toBeNull();
  });

  it("shows the match result in a pop-up", async () => {
    const user = userEvent.setup();
    mockApi.tableMatchView.mockResolvedValue(bench(matchView({ status: { type: "finished", winners: [0], reason: "Health reached 0" } })));
    go();
    const popup = await screen.findByRole("dialog", { name: "Match over" });
    expect(within(popup).getByRole("heading", { name: "Player 1 won" })).toBeInTheDocument();
    await user.click(within(popup).getByRole("button", { name: "Close" }));
    expect(screen.queryByRole("dialog", { name: "Match over" })).toBeNull();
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

describe("playing against the computer", () => {
  it("lets the computer play Player 2 at a chosen level", async () => {
    const user = userEvent.setup();
    mockApi.startTableMatch.mockResolvedValue(bench(seen(0)));
    go();
    await screen.findByLabelText("Player 1 setup");
    await user.selectOptions(screen.getByLabelText("Player 1 deck"), decks[0].id);
    await user.selectOptions(screen.getByLabelText("Player 2 deck"), decks[2].id);
    await user.selectOptions(screen.getByLabelText("Player 2 is played by"), "normal");
    await user.click(screen.getByRole("button", { name: "Start match" }));
    await waitFor(() => expect(mockApi.startTableMatch).toHaveBeenCalled());
    expect(mockApi.startTableMatch.mock.lastCall![0]).toMatchObject({ developer: false, seats: [{ name: "" }, { name: "Computer", ai: "normal" }] });
    expect(JSON.parse(localStorage.getItem("table-setup:p1")!).computer).toBe("normal");
  });

  it("reads a saved Medium or Hard choice as Normal", async () => {
    localStorage.setItem("table-setup:p1", JSON.stringify({ computer: "hard" }));
    go();
    await screen.findByLabelText("Player 1 setup");
    expect(screen.getByLabelText("Player 2 is played by")).toHaveValue("normal");
  });

  it("lets a creator-made opponent play Player 2", async () => {
    const user = userEvent.setup();
    const devotee = snap.aiOpponents.find((o) => o.name === "Fire Devotee")!;
    const bot = snap.aiOpponents.find((o) => o.name === "Tutorial Bot")!;
    mockApi.getSetup.mockResolvedValue({ ...snap, aiOpponents: [devotee, { ...bot, data: { ...bot.data, hidden: true } }] });
    mockApi.startTableMatch.mockResolvedValue(bench(seen(0)));
    go();
    await screen.findByLabelText("Player 1 setup");
    const picker = screen.getByLabelText("Player 2 is played by");
    // Hidden opponents are only for the test bench.
    expect(within(picker).queryByRole("option", { name: /Tutorial Bot/ })).toBeNull();
    await user.selectOptions(screen.getByLabelText("Player 1 deck"), decks[0].id);
    await user.selectOptions(screen.getByLabelText("Player 2 deck"), decks[2].id);
    await user.selectOptions(picker, `opp:${devotee.id}`);
    expect(screen.getByText(/A themed boss devoted to Fire/)).toBeInTheDocument();
    expect(screen.getByLabelText("Player 2 name")).toHaveAttribute("placeholder", "Fire Devotee");
    await user.click(screen.getByRole("button", { name: "Start match" }));
    await waitFor(() => expect(mockApi.startTableMatch).toHaveBeenCalled());
    const sent = mockApi.startTableMatch.mock.lastCall![0];
    expect(sent.opponents).toEqual([null, devotee.id]);
    expect(sent.seats ?? []).not.toContainEqual(expect.objectContaining({ ai: expect.anything() }));
    expect(JSON.parse(localStorage.getItem("table-setup:p1")!).computer).toBe(`opp:${devotee.id}`);
  });

  it("names a creator-made opponent in the status line", async () => {
    const ai = [{ player: 1, level: "normal" as const, name: "Fire Devotee", study: ["Plays to win."] }];
    mockApi.tableMatchView.mockResolvedValue({ ...bench(seen(0, { activePlayer: 1 })), ai, aiToAct: true });
    mockApi.tableAiStep.mockReturnValue(new Promise(() => {}));
    go();
    expect(await screen.findByRole("status")).toHaveTextContent("(Fire Devotee) is");
  });

  it("shows what a creator-made opponent says in a bubble and in the log", async () => {
    const ai = [{ player: 1, level: "normal" as const, name: "Fire Devotee", study: [] }];
    const view = seen(0);
    const aiTalk = [{ player: 1, name: "Fire Devotee", text: "Kneel before the flame.", turn: 1, seq: view.log[0].seq }];
    mockApi.tableMatchView.mockResolvedValue({ ...bench(view), ai, aiTalk });
    go();
    expect(await screen.findByRole("note", { name: "Fire Devotee says" })).toHaveTextContent("Kneel before the flame.");
    const log = screen.getByLabelText("Match log");
    expect(within(log).getByText(/Fire Devotee: “Kneel before the flame.”/)).toBeInTheDocument();
  });

  it("shows a creator-made opponent's staged goals in the thinking panel", async () => {
    const ai = [{ player: 1, level: "normal" as const, name: "Super Healer", study: ["Plays to win."], stages: ["Health: aiming for 24 now, 30 by round 5; has 22, behind by 2."] }];
    mockApi.tableMatchView.mockResolvedValue({ ...bench(seen(0)), ai });
    go();
    const panel = await screen.findByLabelText("Computer thinking");
    expect(within(panel).getByLabelText("Player 2 staged goals")).toHaveTextContent("behind by 2");
  });

  it("shows why the computer lost after a developer match", async () => {
    const ai = [{ player: 1, level: "easy" as const, study: [] }];
    const aiReport = {
      player: 1,
      name: "Player 2",
      verdict: "A bad matchup: its Fire deck is weak against Water.",
      how: "It lost on turn 14 (round 7): Health reached 0.",
      onPurpose: false,
      points: ["Its worst round was round 5, losing about 4.0 cards of advantage."],
      standing: [0, 1.2, -0.5, -2, -4],
    };
    const over = seen(0, { status: { type: "finished", winners: [0], reason: "Player 2 lost" } });
    mockApi.tableMatchView.mockResolvedValue({ ...bench(over), ai, aiReport });
    go();
    const report = await screen.findByRole("region", { name: "Why Player 2 lost" });
    expect(report).toHaveTextContent("A bad matchup");
    expect(report).toHaveTextContent("Health reached 0");
    expect(report).toHaveTextContent("Its worst round was round 5");
    expect(within(report).getByRole("img", { name: /Standing by round/ })).toBeInTheDocument();
  });

  it("lets the computer move on its turn without a hand-over screen", async () => {
    const ai = [{ player: 1, level: "normal" as const, study: ["Bring the opponent's Health to 0 or less, and keep its own above it."] }];
    const theirTurn = { ...bench(seen(0, { activePlayer: 1 })), ai, aiToAct: true };
    const myTurn = { ...bench(seen(0, { activePlayer: 0, version: 1 })), commands: 1, ai, aiToAct: false, aiNote: "Player 2: end turn (nothing better to do this turn)" };
    mockApi.tableMatchView.mockResolvedValue(theirTurn);
    mockApi.tableAiStep.mockResolvedValue(myTurn);
    go();
    expect(await screen.findByLabelText("Player 1's side")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /show my cards/ })).toBeNull();
    expect(screen.getByRole("status")).toHaveTextContent("Player 2 (Normal) is");
    await waitFor(() => expect(mockApi.tableAiStep).toHaveBeenCalledWith({ type: "player", player: 0 }));
    expect(await screen.findByText(/Last computer move: Player 2: end turn/)).toBeInTheDocument();
    // Once it is the person's turn the computer waits.
    await new Promise((r) => setTimeout(r, 900));
    expect(mockApi.tableAiStep).toHaveBeenCalledTimes(1);
    fireEvent.click(screen.getByText("What the computer read from the rules"));
    expect(screen.getByText(/Bring the opponent's Health to 0/)).toBeInTheDocument();
  });

  it("offers to try again when a computer move fails", async () => {
    const ai = [{ player: 1, level: "easy" as const, study: [] }];
    const theirTurn = { ...bench(seen(0, { activePlayer: 1 })), ai, aiToAct: true };
    mockApi.tableMatchView.mockResolvedValue(theirTurn);
    mockApi.tableAiStep.mockRejectedValueOnce(new Error("the computer player stopped")).mockResolvedValue({ ...bench(seen(0, { activePlayer: 0, version: 1 })), commands: 1, ai, aiToAct: false });
    go();
    const retry = await screen.findByRole("button", { name: "Let the computer try again" }, { timeout: 3000 });
    expect(mockApi.tableAiStep).toHaveBeenCalledTimes(1);
    fireEvent.click(retry);
    await waitFor(() => expect(mockApi.tableAiStep).toHaveBeenCalledTimes(2));
    await waitFor(() => expect(screen.queryByRole("button", { name: "Let the computer try again" })).toBeNull());
  });
});

describe("the Realms table", () => {
  const realms = (more: object = {}) => ({ ...snap, rules: { ...snap.rules, table: { mode: "realms" as const, ...more } } });
  const open = async (patch: Partial<MatchView> = {}, more: Partial<BenchView> = {}, table: object = {}) => {
    mockApi.getSetup.mockResolvedValue(realms(table));
    mockApi.tableMatchView.mockResolvedValue({ ...bench(seen(0, patch)), ...more });
    const user = userEvent.setup();
    go();
    await takeDevice(user);
    return user;
  };
  const back = () => document.querySelector<HTMLElement>(".rt-back")!.style.backgroundImage;

  it("keeps the log away until it is opened, and remembers that", async () => {
    const user = await open();
    const button = await screen.findByRole("button", { name: "Log" });
    expect(button).toHaveAttribute("aria-expanded", "false");
    expect(screen.queryByLabelText("Match log")).toBeNull();
    await user.click(button);
    expect(screen.getByLabelText("Match log")).toBeInTheDocument();
    expect(localStorage.getItem("table-log")).toBe("open");
    await user.click(screen.getByRole("button", { name: "Hide log" }));
    expect(screen.queryByLabelText("Match log")).toBeNull();
  });

  it("offers no restart or other match in a campaign, run or tournament", async () => {
    mockApi.getSetup.mockResolvedValue(realms());
    mockApi.tableMatchView.mockResolvedValue({ ...bench(seen(0)), ai: [{ player: 1, level: "normal", study: [] }] });
    for (const staged of [false, true]) {
      const { unmount } = render(
        <MemoryRouter>
          <PlayTable projectId="p" player staged={staged} onLeave={() => undefined} />
        </MemoryRouter>,
      );
      await userEvent.click(await screen.findByRole("button", { name: "Match options" }));
      expect(screen.getByRole("button", { name: "Concede" })).toBeInTheDocument();
      for (const name of ["Restart", "New match"]) expect(screen.queryAllByRole("button", { name })).toHaveLength(staged ? 0 : 1);
      unmount();
    }
  });

  it("ends the turn, and keeps the rest behind the menu", async () => {
    const user = await open();
    expect(await screen.findByText("Your turn")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Concede" })).toBeNull();
    await user.click(screen.getByRole("button", { name: "Match options" }));
    expect(screen.getByRole("button", { name: "Concede" })).toBeEnabled();
    await user.click(screen.getByRole("button", { name: "End turn" }));
    expect(mockApi.tableMatchCommand).toHaveBeenCalledWith(0, { type: "endTurn" }, { type: "player", player: 0 }, 0);
  });

  it("shows a card's details over the board until the bare table is clicked", async () => {
    const user = await open();
    const hand = await screen.findByLabelText("Hand of Player 1");
    await user.click(within(hand).getAllByRole("button")[0]);
    expect(screen.getByRole("button", { name: "Close the card details" })).toBeInTheDocument();
    await user.click(screen.getByLabelText("Middle of the table"));
    expect(screen.queryByRole("button", { name: "Close the card details" })).toBeNull();
  });

  it("uses the match's own background before the table's", async () => {
    await open({}, { background: { scene: "gloom" } }, { theme: { backgroundScene: "ember" } });
    await screen.findByText("Your turn");
    expect(back()).toContain("gloom");
  });

  it("uses the table's background otherwise", async () => {
    await open({}, {}, { theme: { backgroundScene: "ember" } });
    await screen.findByText("Your turn");
    expect(back()).toContain("ember");
  });

  const ai = [{ player: 1, name: "Mogrim", level: "normal" }] as unknown as BenchView["ai"];
  const openAlone = (patch: Partial<MatchView>) => {
    mockApi.getSetup.mockResolvedValue(realms({ centerPopups: true }));
    mockApi.tableMatchView.mockResolvedValue({ ...bench(seen(0, patch)), ai });
    go();
  };

  it("only says that the computer is choosing, without its options", async () => {
    const players = matchView().players.map((p, i) => ({ ...p, name: ["Ada", "Mogrim"][i] }));
    openAlone({ players, activePlayer: 1, choice: { player: 1, prompt: "Choose targets for Sacrifice", min: 1, max: 1, source: 5, options: [] } as unknown as MatchView["choice"] });
    expect(await screen.findByText("Mogrim is choosing.")).toBeInTheDocument();
    expect(screen.queryByText(/Switch to their view/)).toBeNull();
    expect(screen.queryByRole("button", { name: "Confirm" })).toBeNull();
  });

  it("says why the player lost, not why the match was over", async () => {
    const players = matchView().players.map((p, i) => ({ ...p, outcome: i === 0 ? { type: "lost" as const, reason: "conceded" } : null }));
    openAlone({ players, status: { type: "finished", winners: [1], reason: "every other player lost" } });
    const over = await screen.findByRole("dialog", { name: "Match over" });
    expect(over).toHaveTextContent("Defeat");
    expect(over).toHaveTextContent("You conceded");
    expect(over).not.toHaveTextContent("Every other player lost");
  });

  it("keeps every card inside its row", () => {
    // Room for all at full height.
    expect(fitCards(3, 1000, 200, 8)).toEqual({ height: 200, overlap: 0 });
    // Smaller first, then over each other, and never wider than the row.
    for (const n of [8, 14, 30, 60]) {
      const { height, overlap } = fitCards(n, 1000, 200, 8);
      const card = (height * 5) / 7;
      expect(card * n + 8 * (n - 1) - overlap * (n - 1)).toBeLessThanOrEqual(1001);
      expect(height).toBeGreaterThanOrEqual(130);
    }
  });
});

describe("a match set up by a front end", () => {
  it("brings each deck's paired deck, the opponent's hidden one too", async () => {
    const s = demoSnapshot();
    s.rules.deck.secondary = { primaryLabel: "Main deck", label: "Side deck", zone: "command", shuffle: false, required: true, minSize: 0, maxSize: 15 };
    mockApi.getSetup.mockResolvedValue(s);
    const side = (id: string, count: number): Deck => ({ ...decks[0], id, name: id, kind: "secondary", leaderId: null, cards: [{ cardId: byName("Fireball").id, count }] });
    const mine = { ...decks[0], leaderId: null, secondaryId: "s1" };
    const rival = { ...decks[1], leaderId: null, secondaryId: "s2" };
    mockApi.listDecks.mockResolvedValue([mine, side("s1", 1)]);
    mockApi.startTableMatch.mockResolvedValue(bench(matchView()));
    render(<PlayTable projectId="p" player autoStart preset={{ mode: "computer", computer: "normal", decks: [mine.id, rival.id], rival, rivalSecond: side("s2", 2) }} />);
    await waitFor(() => expect(mockApi.startTableMatch).toHaveBeenCalled());
    expect(mockApi.startTableMatch.mock.lastCall![0].secondary.map((d: string[]) => d.length)).toEqual([1, 2]);
  });
});
