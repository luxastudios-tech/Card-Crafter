import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import demoDecks from "../../crates/cardforge-core/demo/decks.json";
import type { BenchTools, BenchView, Card, Deck, DeckReport, MatchCardView, MatchView } from "./api/types";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";
import { config, info, projectView } from "./test/fixtures";

const mockApi = vi.hoisted(() => ({
  getAppInfo: vi.fn(),
  getConfig: vi.fn(),
  currentProject: vi.fn(),
  getSetup: vi.fn(),
  listCards: vi.fn(),
  customEffectReport: vi.fn(),
  testMatchView: vi.fn(),
  startTestMatch: vi.fn(),
  testMatchCommand: vi.fn(),
  testMatchAiStep: vi.fn(),
  restartTestMatch: vi.fn(),
  endTestMatch: vi.fn(),
  testMatchUndo: vi.fn(),
  testMatchRedo: vi.fn(),
  testMatchViewAt: vi.fn(),
  saveTestReplay: vi.fn(),
  listTestReplays: vi.fn(),
  deleteTestReplay: vi.fn(),
  openTestReplay: vi.fn(),
  listDecks: vi.fn(),
  checkDeck: vi.fn(),
  logFrontendError: vi.fn(),
}));
vi.mock("./api/client", async (orig) => {
  const actual = await orig<typeof import("./api/client")>();
  return { ...actual, api: mockApi };
});

import { App } from "./App";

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
// The Earth deck is made to break the rules here.
const badReport: DeckReport = { ...goodReport, valid: false, problems: [{ kind: "tooFew", message: "the deck has 15 cards; it needs at least 20" }] };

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
  mockApi.testMatchView.mockResolvedValue(null);
  mockApi.listTestReplays.mockResolvedValue([]);
  mockApi.listDecks.mockResolvedValue(decks);
  mockApi.checkDeck.mockImplementation(async (id: string) => (id === decks[1].id ? badReport : goodReport));
  mockApi.logFrontendError.mockResolvedValue(undefined);
});

function go() {
  window.location.hash = "#/bench";
  render(<App />);
}

describe("test bench setup", () => {
  it("can let the computer play a side, and pause it", async () => {
    const user = userEvent.setup();
    const ai = [{ player: 1, level: "easy" as const, study: [] }];
    // Player 2 is the active player and the computer: it moves by itself.
    const before = { ...bench(matchView({ activePlayer: 1 })), toAct: 1, ai, aiToAct: true };
    const after = { ...bench(matchView({ activePlayer: 0, version: 1 })), commands: 1, toAct: 0, ai, aiToAct: false, aiNote: "Player 2: end turn (nothing better to do this turn)", aiWeighed: ["play Ember Scout (-0.4)"] };
    let latest: typeof before | null = null;
    mockApi.testMatchView.mockImplementation(async () => latest);
    mockApi.startTestMatch.mockImplementation(async () => (latest = before));
    mockApi.testMatchAiStep.mockImplementation(async () => (latest = after));
    go();
    await screen.findByLabelText("Player 1 setup");
    await user.selectOptions(screen.getByLabelText("Player 1 deck"), decks[0].id);
    await user.selectOptions(screen.getByLabelText("Player 2 deck"), decks[2].id);
    await user.selectOptions(screen.getByLabelText("Player 2 is played by"), "easy");
    await user.click(screen.getByRole("button", { name: "Start match" }));
    await waitFor(() => expect(mockApi.startTestMatch).toHaveBeenCalled());
    expect(mockApi.startTestMatch.mock.lastCall![0].seats).toEqual([{}, { ai: "easy" }]);
    expect(await screen.findByLabelText("Pause the computer")).toBeInTheDocument();
    await waitFor(() => expect(mockApi.testMatchAiStep).toHaveBeenCalledTimes(1));
    expect(await screen.findByText(/Last computer move/)).toBeInTheDocument();
    expect(screen.getByText(/Also weighed: play Ember Scout \(-0\.4\)/)).toBeInTheDocument();
  });

  it("starts a match with a saved deck for each player", async () => {
    const user = userEvent.setup();
    mockApi.startTestMatch.mockResolvedValue(bench(matchView()));
    go();
    const p1 = await screen.findByLabelText("Player 1 setup");
    expect(screen.getByRole("button", { name: "Start match" })).toBeDisabled();
    await user.selectOptions(screen.getByLabelText("Player 1 deck"), "Fire demo deck (75 cards)");
    await user.selectOptions(screen.getByLabelText("Player 2 deck"), decks[2].id);
    expect(within(p1).getByText("Valid")).toBeInTheDocument();
    expect(within(p1).getByRole("link", { name: "Edit in Deck Builder" })).toHaveAttribute("href", `#/decks/${decks[0].id}`);
    await user.type(screen.getByLabelText("Seed"), "12a3");
    await user.selectOptions(screen.getByLabelText("Goes first"), "1");
    await user.click(screen.getByRole("button", { name: "Start match" }));
    await waitFor(() => expect(mockApi.startTestMatch).toHaveBeenCalled());
    const [setup, viewer] = mockApi.startTestMatch.mock.lastCall!;
    expect(setup.decks[0]).toHaveLength(75);
    expect(setup.decks[1]).toHaveLength(75);
    expect(setup.decks[0].filter((id: string) => id === decks[0].cards[0].cardId)).toHaveLength(decks[0].cards[0].count);
    expect(setup.seed).toBe(123);
    expect(setup.firstPlayer).toBe(1);
    expect(viewer).toEqual({ type: "developer" });
    expect(await screen.findByLabelText("Player 1")).toBeInTheDocument();
    // The choices are remembered for next time.
    const saved = JSON.parse(localStorage.getItem("bench-setup:p1")!);
    expect(saved.seed).toBe("123");
    expect(saved.deckIds).toEqual([decks[0].id, decks[2].id]);
  });

  it("picks a secondary deck for each player when the game has one", async () => {
    const user = userEvent.setup();
    const s = demoSnapshot();
    s.rules.deck.secondary = { primaryLabel: "Main", label: "Extra", zone: "leader", shuffle: false, required: true, minSize: 0, maxSize: 15 };
    mockApi.getSetup.mockResolvedValue(s);
    const extra = { ...decks[1], id: "x1", name: "My extras", kind: "secondary" as const, leaderId: null, cards: decks[1].cards.slice(0, 2) };
    mockApi.listDecks.mockResolvedValue([...decks, extra]);
    mockApi.startTestMatch.mockResolvedValue(bench(matchView()));
    go();
    await screen.findByLabelText("Player 1 setup");
    // Secondary decks are not offered as main decks.
    expect(within(screen.getByLabelText("Player 1 deck")).queryByRole("option", { name: /My extras/ })).not.toBeInTheDocument();
    await user.selectOptions(screen.getByLabelText("Player 1 deck"), decks[0].id);
    await user.selectOptions(screen.getByLabelText("Player 2 deck"), decks[2].id);
    // Required: the match waits for both.
    expect(screen.getByRole("button", { name: "Start match" })).toBeDisabled();
    await user.selectOptions(screen.getByLabelText("Player 1 Extra deck"), "x1");
    await user.selectOptions(screen.getByLabelText("Player 2 Extra deck"), "x1");
    await user.click(screen.getByRole("button", { name: "Start match" }));
    await waitFor(() => expect(mockApi.startTestMatch).toHaveBeenCalled());
    const [setup] = mockApi.startTestMatch.mock.lastCall!;
    const n = extra.cards.reduce((a, e) => a + e.count, 0);
    expect(setup.secondary[0]).toHaveLength(n);
    expect(setup.secondary[1]).toHaveLength(n);
    expect(setup.decks[0]).toHaveLength(75);
  });

  it("starts each player with their deck's leader when the game has a leader rule", async () => {
    const user = userEvent.setup();
    const s = demoSnapshot();
    s.rules.deck.leader = { label: "Commander" };
    mockApi.getSetup.mockResolvedValue(s);
    const pyra = cards.find((c) => c.name === "Pyros, the Undying Flame")!;
    // The Water deck has lost its leader.
    const withLeader = decks.map((d, i) => (i === 2 ? { ...d, leaderId: null } : d));
    mockApi.listDecks.mockResolvedValue(withLeader);
    mockApi.checkDeck.mockImplementation(async (id: string) => ({ ...goodReport, leader: { label: "Commander", cardId: withLeader.find((d) => d.id === id)!.leaderId ?? null, elements: [], allowedElements: [], countsTowardSize: false } }));
    mockApi.startTestMatch.mockResolvedValue(bench(matchView()));
    go();
    const p1 = await screen.findByLabelText("Player 1 setup");
    await user.selectOptions(screen.getByLabelText("Player 1 deck"), decks[0].id);
    await user.selectOptions(screen.getByLabelText("Player 2 deck"), decks[2].id);
    expect(within(p1).getByLabelText("Player 1 Commander")).toHaveTextContent("Commander: Pyros, the Undying Flame");
    expect(screen.getByLabelText("Player 2 Commander")).toHaveTextContent("none chosen");
    await user.click(screen.getByRole("button", { name: "Start match" }));
    await waitFor(() => expect(mockApi.startTestMatch).toHaveBeenCalled());
    expect(mockApi.startTestMatch.mock.lastCall![0].leaders).toEqual([pyra.id, null]);
  });

  it("needs decks that follow the rules unless testing allows them", async () => {
    const user = userEvent.setup();
    mockApi.startTestMatch.mockResolvedValue(bench(matchView()));
    go();
    const p2 = await screen.findByLabelText("Player 2 setup");
    await user.selectOptions(screen.getByLabelText("Player 1 deck"), decks[0].id);
    await user.selectOptions(screen.getByLabelText("Player 2 deck"), decks[1].id);
    expect(within(p2).getByText("1 problem")).toBeInTheDocument();
    expect(within(p2).getByText(/needs at least 20/)).toBeInTheDocument();
    const startBtn = screen.getByRole("button", { name: "Start match" });
    expect(startBtn).toBeDisabled();
    await user.click(screen.getByRole("checkbox", { name: /Allow decks that break the rules/ }));
    expect(startBtn).toBeEnabled();
    await user.click(startBtn);
    await waitFor(() => expect(mockApi.startTestMatch).toHaveBeenCalled());
  });

  it("says where an ability works instead of offering it elsewhere", async () => {
    const user = userEvent.setup();
    const v = matchView();
    for (const z of v.zones) z.cards = z.cards?.map((c) => ({ ...c, activated: c.activated.map((a) => ({ ...a, onlyIn: "play" })) })) ?? null;
    mockApi.testMatchView.mockResolvedValue(bench(v));
    go();
    await user.click(within(await screen.findByLabelText("Player 1")).getByRole("button", { name: "Ember Scout (#2)" }));
    const ability = within(screen.getByLabelText("Card details")).getByRole("button", { name: "Attack the player" });
    expect(ability).toBeDisabled();
    expect(ability).toHaveAttribute("title", "Only while the card is in play");
  });

  it("points to the Deck Builder when there are no decks", async () => {
    mockApi.listDecks.mockResolvedValue([]);
    go();
    const note = (await screen.findByText(/no decks yet/)).closest("div")!;
    expect(within(note).getByRole("link", { name: "Deck Builder" })).toHaveAttribute("href", "#/decks");
  });

  it("warns about abilities whose effects cannot run", async () => {
    mockApi.customEffectReport.mockResolvedValue({ dependencies: [], warnings: [{ effectId: "my.burn", place: "Card \"Imp\"", message: "The effect is not installed." }] });
    go();
    expect(await screen.findByText(/cannot run/)).toBeInTheDocument();
    expect(screen.getByText("my.burn")).toBeInTheDocument();
  });
});

describe("test bench match", () => {
  it("shows both players' zones and acts with a selected card", async () => {
    const user = userEvent.setup();
    mockApi.testMatchView.mockResolvedValue(bench(matchView()));
    mockApi.testMatchCommand.mockResolvedValue(bench(matchView()));
    go();
    const p1 = await screen.findByLabelText("Player 1");
    const p2 = screen.getByLabelText("Player 2");
    expect(within(p2).getByRole("button", { name: "Tide Warden (#5)" })).toBeInTheDocument();
    expect(within(p1).getByLabelText("10 face-down cards")).toBeInTheDocument();
    expect(screen.getByText("Player 1 played Ember Scout.")).toBeInTheDocument();

    await user.click(within(p1).getByRole("button", { name: "Ember Scout (#2)" }));
    const details = screen.getByLabelText("Card details");
    await user.click(within(details).getByRole("button", { name: "Play" }));
    expect(mockApi.testMatchCommand).toHaveBeenLastCalledWith(0, { type: "playCard", instance: 2, zone: null, onto: null, payment: [] }, { type: "developer" });

    // Units on the field show their activated abilities.
    await user.click(within(p2).getByRole("button", { name: "Tide Warden (#5)" }));
    await user.click(within(screen.getByLabelText("Card details")).getByRole("button", { name: "Attack the player" }));
    expect(mockApi.testMatchCommand).toHaveBeenLastCalledWith(1, { type: "activate", instance: 5, ability: "atk", payment: [] }, { type: "developer" });

    // Resources, drawing and turn controls.
    await user.click(screen.getByRole("button", { name: "Raise Energy of Player 2" }));
    expect(mockApi.testMatchCommand).toHaveBeenLastCalledWith(0, { type: "adjustResource", player: 1, resource: snap.resources.find((r) => r.name === "Energy")!.id, amount: 1 }, { type: "developer" });
    await user.click(within(p2).getAllByRole("button", { name: "Draw extra" })[0]);
    expect(mockApi.testMatchCommand).toHaveBeenLastCalledWith(0, { type: "draw", player: 1, count: 1 }, { type: "developer" });
    await user.click(screen.getByRole("button", { name: "End turn" }));
    expect(mockApi.testMatchCommand).toHaveBeenLastCalledWith(0, { type: "endTurn" }, { type: "developer" });
  });

  it("answers a target choice for the choosing player, by list or by clicking cards", async () => {
    const user = userEvent.setup();
    const choice = {
      player: 0,
      prompt: "Choose a Unit to hit",
      min: 1,
      max: 1,
      options: [
        { type: "card" as const, instance: 5, cardId: byName("Tide Warden").id, name: "Tide Warden" },
        { type: "card" as const, instance: 6, cardId: byName("Moss Golem").id, name: "Moss Golem" },
      ],
    };
    mockApi.testMatchView.mockResolvedValue(bench(matchView({ choice })));
    mockApi.testMatchCommand.mockResolvedValue(bench(matchView()));
    go();
    const panel = await screen.findByRole("region", { name: "Choice" });
    expect(within(panel).getByRole("button", { name: "Confirm" })).toBeDisabled();
    await user.click(within(screen.getByLabelText("Player 2")).getByRole("button", { name: "Moss Golem (#6)" }));
    expect(within(panel).getByRole("radio", { name: /Moss Golem/ })).toBeChecked();
    await user.click(within(panel).getByRole("button", { name: "Confirm" }));
    expect(mockApi.testMatchCommand).toHaveBeenLastCalledWith(0, { type: "choose", options: [1] }, { type: "developer" });
  });

  it("shows decisions in the middle of the screen, without a timer when the bench switched it off", async () => {
    localStorage.setItem(`bench-setup:${projectView.summary.id}`, JSON.stringify({ timer: false }));
    const choice = { player: 0, prompt: "Pick one", min: 1, max: 1, options: [{ type: "label" as const, index: 0, label: "Yes" }] };
    mockApi.testMatchView.mockResolvedValue(bench(matchView({ choice })));
    go();
    const dialog = await screen.findByRole("dialog", { name: "Choice" });
    expect(within(dialog).getByRole("region", { name: "Choice" })).toBeInTheDocument();
    expect(within(dialog).queryByRole("timer")).toBeNull();
  });

  it("picks from the opponent's hand by clicking their cards fanned out face down", async () => {
    const user = userEvent.setup();
    const hidden = (instance: number) => ({ type: "card" as const, instance, cardId: null, name: null, zone: { zone: "hand", owner: 1 } });
    const choice = { player: 0, prompt: "Take a card", min: 1, max: 1, options: [hidden(4), hidden(7)] };
    mockApi.testMatchView.mockResolvedValue(bench(matchView({ choice })));
    mockApi.testMatchCommand.mockResolvedValue(bench(matchView()));
    go();
    const fan = await screen.findByRole("dialog", { name: "Pick from Player 2's hand" });
    const take = within(fan).getByRole("button", { name: "Take this card" });
    expect(take).toBeDisabled();
    // Face down: the buttons do not name the cards.
    expect(within(fan).queryByText("Moss Golem")).not.toBeInTheDocument();
    await user.click(within(fan).getByRole("button", { name: "Card 2 of 2 in Player 2's hand" }));
    expect(within(fan).getByRole("button", { name: "Card 2 of 2 in Player 2's hand" })).toHaveAttribute("aria-pressed", "true");
    await user.click(take);
    expect(mockApi.testMatchCommand).toHaveBeenLastCalledWith(0, { type: "choose", options: [1] }, { type: "developer" });
  });

  it("plays a leader from its zone when the rules allow it", async () => {
    const user = userEvent.setup();
    const base = matchView();
    const leader = { ...inst(9, "Spark Archer", 0), leader: true };
    const view = matchView({
      zones: [...base.zones, { zone: "command", name: "Leader zone", role: "other", owner: 0, visibility: "public", count: 1, cards: [leader] }],
      playableOutsideHand: [9],
    });
    mockApi.testMatchView.mockResolvedValue(bench(view));
    mockApi.testMatchCommand.mockResolvedValue(bench(view));
    go();
    const p1 = await screen.findByLabelText("Player 1");
    await user.click(within(p1).getByRole("button", { name: "Spark Archer (#9)" }));
    await user.click(within(screen.getByLabelText("Card details")).getByRole("button", { name: "Play" }));
    expect(mockApi.testMatchCommand).toHaveBeenLastCalledWith(0, { type: "playCard", instance: 9, zone: null, onto: null, payment: [] }, { type: "developer" });
  });

  it("shows tapped and face-down cards, plays face down and taps from the developer tools", async () => {
    const user = userEvent.setup();
    const hidden: MatchCardView = { ...inst(7, "Moss Golem", 1), cardId: "", name: "", cardTypeId: "", values: {}, activated: [], faceDown: true, hidden: true };
    const tapped: MatchCardView = { ...inst(3, "Spark Archer", 0), tapped: true };
    const v = matchView();
    v.zones = v.zones.map((z) => (z.zone === "field" && z.owner === 1 ? { ...z, cards: [...(z.cards ?? []), hidden] } : z.zone === "field" && z.owner === 0 ? { ...z, cards: [tapped] } : z));
    // Cards whose type lets the player choose get both buttons.
    v.zones = v.zones.map((z) => (z.zone === "hand" ? { ...z, cards: (z.cards ?? []).map((c) => ({ ...c, playFace: "choice" as const })) } : z));
    mockApi.testMatchView.mockResolvedValue(bench(v));
    mockApi.testMatchCommand.mockResolvedValue(bench(v));
    go();
    const p2 = await screen.findByLabelText("Player 2");
    expect(within(p2).getByRole("button", { name: "Face-down card (#7)" })).toHaveTextContent("Face down");
    const p1 = screen.getByLabelText("Player 1");
    const archer = within(p1).getByRole("button", { name: "Spark Archer (#3)" });
    expect(archer).toHaveClass("tapped");
    await user.click(archer);
    await user.click(screen.getByText("Developer tools"));
    await user.click(within(screen.getByLabelText("Card details")).getByRole("button", { name: "Untap" }));
    expect(mockApi.testMatchCommand).toHaveBeenLastCalledWith(0, { type: "setCardState", instance: 3, state: "tapped", value: false }, { type: "developer" });
    await user.click(within(p1).getByRole("button", { name: "Ember Scout (#2)" }));
    await user.click(within(screen.getByLabelText("Card details")).getByRole("button", { name: "Play face down" }));
    expect(mockApi.testMatchCommand).toHaveBeenLastCalledWith(0, { type: "playCard", instance: 2, zone: null, onto: null, payment: [], faceDown: true }, { type: "developer" });
  });

  it("answers a you-may or choose-one decision with one click", async () => {
    const user = userEvent.setup();
    const choice = {
      player: 1,
      prompt: "Raid: pay 2 Energy?",
      min: 1,
      max: 1,
      options: [
        { type: "label" as const, index: 0, label: "Pay 2 Energy" },
        { type: "label" as const, index: 1, label: "No" },
      ],
    };
    mockApi.testMatchView.mockResolvedValue(bench(matchView({ choice })));
    mockApi.testMatchCommand.mockResolvedValue(bench(matchView()));
    go();
    const panel = await screen.findByRole("region", { name: "Choice" });
    expect(within(panel).getByText(/Raid: pay 2 Energy\?/)).toBeInTheDocument();
    expect(within(panel).queryByRole("button", { name: "Confirm" })).not.toBeInTheDocument();
    await user.click(within(panel).getByRole("button", { name: "No" }));
    expect(mockApi.testMatchCommand).toHaveBeenLastCalledWith(1, { type: "choose", options: [1] }, { type: "developer" });
  });

  it("shows who may respond and passes for them", async () => {
    const user = userEvent.setup();
    const stack = [
      { id: 1, controller: 0, source: 1, cardId: null, ability: "Fireball", text: "", targets: [], respondsTo: null, answered: false },
      { id: 2, controller: 1, source: 4, cardId: null, ability: "Counter", text: "", targets: [], respondsTo: 1, answered: false },
    ];
    mockApi.testMatchView.mockResolvedValue(bench(matchView({ responses: true, priority: { player: 0, passed: [] }, stack })));
    mockApi.testMatchCommand.mockResolvedValue(bench(matchView()));
    go();
    const panel = await screen.findByRole("region", { name: "Respond" });
    expect(panel).toHaveTextContent("Player 1 may respond to Counter");
    expect(screen.getByLabelText("Waiting to resolve")).toHaveTextContent("in response to Fireball");
    await user.click(within(panel).getByRole("button", { name: "Pass" }));
    expect(mockApi.testMatchCommand).toHaveBeenLastCalledWith(0, { type: "pass" }, { type: "developer" });
  });

  it("shows refused commands, switches sides and views, and restarts", async () => {
    const user = userEvent.setup();
    mockApi.testMatchView.mockResolvedValue(bench(matchView()));
    mockApi.testMatchCommand.mockResolvedValue(bench(matchView(), "That card cannot be played now: not enough Energy."));
    mockApi.restartTestMatch.mockResolvedValue(bench(matchView()));
    mockApi.endTestMatch.mockResolvedValue(undefined);
    go();
    await screen.findByLabelText("Player 1");
    await user.click(screen.getByRole("button", { name: "Next phase" }));
    expect(await screen.findByText(/not enough Energy/)).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Switch side" }));
    expect(within(screen.getByRole("group", { name: "Acting player" })).getByRole("button", { name: "Player 2" })).toHaveAttribute("aria-pressed", "true");
    await user.click(screen.getByRole("button", { name: "See as Player 2" }));
    await waitFor(() => expect(mockApi.testMatchView).toHaveBeenLastCalledWith({ type: "player", player: 1 }));

    await user.click(screen.getByRole("button", { name: "Restart" }));
    await waitFor(() => expect(mockApi.restartTestMatch).toHaveBeenCalledWith({ type: "player", player: 1 }));
    await user.click(screen.getByRole("button", { name: "New match" }));
    expect(await screen.findByRole("button", { name: "Start match" })).toBeInTheDocument();
  });

  it("offers only the plays the card type allows, reveals face-down cards and draws within the limit", async () => {
    const user = userEvent.setup();
    const v = matchView({ draw: { mode: "manual", limit: 1, left: 1 }, reveal: true });
    const own: MatchCardView = { ...inst(3, "Spark Archer", 0), faceDown: true };
    v.zones = v.zones.map((z) =>
      z.zone === "hand" && z.owner === 0
        ? { ...z, cards: [{ ...inst(1, "Fireball", 0), playFace: "up" as const }, { ...inst(2, "Ember Scout", 0), playFace: "down" as const }] }
        : z.zone === "field" && z.owner === 0
          ? { ...z, cards: [own] }
          : z,
    );
    mockApi.testMatchView.mockResolvedValue(bench(v));
    mockApi.testMatchCommand.mockResolvedValue(bench(v));
    go();
    const p1 = await screen.findByLabelText("Player 1");
    const details = () => within(screen.getByLabelText("Card details"));

    await user.click(within(p1).getByRole("button", { name: "Fireball (#1)" }));
    expect(details().getByRole("button", { name: "Play" })).toBeInTheDocument();
    expect(details().queryByRole("button", { name: "Play face down" })).toBeNull();

    await user.click(within(p1).getByRole("button", { name: "Ember Scout (#2)" }));
    expect(details().queryByRole("button", { name: "Play" })).toBeNull();
    await user.click(details().getByRole("button", { name: "Play face down" }));
    expect(mockApi.testMatchCommand).toHaveBeenLastCalledWith(0, { type: "playCard", instance: 2, zone: null, onto: null, payment: [], faceDown: true }, { type: "developer" });

    await user.click(within(p1).getByRole("button", { name: "Spark Archer (#3)" }));
    await user.click(details().getByRole("button", { name: "Reveal" }));
    expect(mockApi.testMatchCommand).toHaveBeenLastCalledWith(0, { type: "reveal", instance: 3 }, { type: "developer" });

    await user.click(within(p1).getByRole("button", { name: "Draw (1 left)" }));
    expect(mockApi.testMatchCommand).toHaveBeenLastCalledWith(0, { type: "drawCard" }, { type: "developer" });
    // Only the active player draws for the turn.
    expect(within(screen.getByLabelText("Player 2")).queryByRole("button", { name: /left\)/ })).toBeNull();
  });
});

describe("test bench tools", () => {
  const tools = (n: number, extra: Partial<BenchTools> = {}): BenchTools => ({
    startLog: 0,
    history: Array.from({ length: n }, (_, i) => ({ player: i % 2, kind: i === 0 ? "playCard" : "endTurn", logEnd: i + 1 })),
    redo: 0,
    ...extra,
  });
  const withTools = (t: BenchTools, view = matchView()): BenchView => ({ ...bench(view), commands: t.history.length, tools: t });
  const log = [
    { seq: 1, turn: 1, text: "Player 1 played Ember Scout." },
    { seq: 2, turn: 1, text: "Player 1 ended their turn." },
  ];

  it("undoes and redoes with the buttons and the keyboard", async () => {
    const user = userEvent.setup();
    mockApi.testMatchView.mockResolvedValue(withTools(tools(2), matchView({ log })));
    mockApi.testMatchUndo.mockResolvedValue(withTools(tools(1, { redo: 1 })));
    mockApi.testMatchRedo.mockResolvedValue(withTools(tools(2), matchView({ log })));
    go();
    const undo = await screen.findByRole("button", { name: "Undo" });
    expect(undo).toHaveAttribute("title", "Undo: End turn (Ctrl+Z)");
    expect(screen.getByRole("button", { name: "Redo" })).toBeDisabled();
    await user.click(undo);
    await waitFor(() => expect(mockApi.testMatchUndo).toHaveBeenCalledWith(1, { type: "developer" }));
    const redo = await screen.findByRole("button", { name: "Redo (1)" });
    await user.click(redo);
    await waitFor(() => expect(mockApi.testMatchRedo).toHaveBeenCalledTimes(1));
    await screen.findByRole("button", { name: "Redo" });
    await user.keyboard("{Control>}z{/Control}");
    await waitFor(() => expect(mockApi.testMatchUndo).toHaveBeenCalledTimes(2));
    await screen.findByRole("button", { name: "Redo (1)" });
    await user.keyboard("{Control>}y{/Control}");
    await waitFor(() => expect(mockApi.testMatchRedo).toHaveBeenCalledTimes(2));
  });

  it("lists the history and looks back at an earlier step without acting there", async () => {
    const user = userEvent.setup();
    mockApi.testMatchView.mockResolvedValue(withTools(tools(2), matchView({ log })));
    mockApi.testMatchViewAt.mockResolvedValue(withTools(tools(2, { step: 1 }), matchView({ log: log.slice(0, 1) })));
    mockApi.testMatchUndo.mockResolvedValue(withTools(tools(1, { redo: 1 })));
    go();
    const history = await screen.findByLabelText("History");
    expect(within(history).getByText("Step 2 of 2 (now)")).toBeInTheDocument();
    const first = within(history).getByRole("button", { name: "1. Player 1 · Play a card" });
    expect(first.parentElement).toHaveTextContent("Player 1 played Ember Scout.");
    await user.click(first);
    await waitFor(() => expect(mockApi.testMatchViewAt).toHaveBeenCalledWith(1, { type: "developer" }));
    const banner = await screen.findByRole("region", { name: "Looking back" });
    expect(banner).toHaveTextContent("Looking back at step 1 of 2");
    expect(screen.getByRole("button", { name: "Next phase" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Undo" })).toBeDisabled();
    // A later step's log line is not shown while looking back.
    expect(within(history).getByRole("button", { name: "2. Player 2 · End turn" }).parentElement).not.toHaveTextContent("ended");
    await user.click(within(banner).getByRole("button", { name: "Continue from here" }));
    await waitFor(() => expect(mockApi.testMatchUndo).toHaveBeenCalledWith(1, { type: "developer" }));
    await waitFor(() => expect(screen.queryByRole("region", { name: "Looking back" })).not.toBeInTheDocument());
  });

  it("saves a replay, then lists, watches and deletes it from the setup", async () => {
    const user = userEvent.setup();
    localStorage.setItem("bench-setup:p1", JSON.stringify({ deckIds: [decks[0].id, decks[2].id], seed: "", firstPlayer: "", allowInvalid: false }));
    mockApi.testMatchView.mockResolvedValue(withTools(tools(2), matchView({ log })));
    mockApi.saveTestReplay.mockResolvedValue("20261210-0001.json");
    const summary = { file: "20261210-0001.json", name: "My replay", savedAt: "2026-12-10T04:00:00Z", commands: 2, seed: 42 };
    go();
    await user.click(await screen.findByRole("button", { name: "Save replay" }));
    const name = screen.getByLabelText("Replay name");
    expect(name).toHaveValue(`${decks[0].name} vs ${decks[2].name}, turn 1`);
    await user.clear(name);
    await user.type(name, "My replay");
    mockApi.listTestReplays.mockResolvedValue([summary]);
    await user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(mockApi.saveTestReplay).toHaveBeenCalledWith("My replay"));
    expect(await screen.findByText(/Saved the replay “My replay”/)).toBeInTheDocument();

    mockApi.endTestMatch.mockResolvedValue(undefined);
    await user.click(screen.getByRole("button", { name: "New match" }));
    const list = await screen.findByLabelText("Saved replays");
    expect(list).toHaveTextContent("My replay");
    expect(list).toHaveTextContent("2 steps · seed 42");
    mockApi.openTestReplay.mockResolvedValue({ ...withTools(tools(2, { step: 0 }), matchView({ log: [] })), error: "The replay stops after step 1 of 2" });
    await user.click(within(list).getByRole("button", { name: "Open My replay on the bench" }));
    await waitFor(() => expect(mockApi.openTestReplay).toHaveBeenCalledWith("20261210-0001.json", { type: "developer" }));
    expect(await screen.findByText("The replay stops after step 1 of 2")).toBeInTheDocument();
    expect(screen.getByRole("region", { name: "Looking back" })).toHaveTextContent("step 0 of 2");

    await user.click(screen.getByRole("button", { name: "New match" }));
    mockApi.deleteTestReplay.mockResolvedValue(undefined);
    await user.click(within(await screen.findByLabelText("Saved replays")).getByRole("button", { name: "Delete My replay" }));
    mockApi.listTestReplays.mockResolvedValue([]);
    await user.click(screen.getByRole("button", { name: "Delete replay" }));
    await waitFor(() => expect(mockApi.deleteTestReplay).toHaveBeenCalledWith("20261210-0001.json"));
    await waitFor(() => expect(screen.queryByLabelText("Saved replays")).not.toBeInTheDocument());
  });
});
