import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import demoDecks from "../../crates/cardforge-core/demo/decks.json";
import type { Deck, DeckReport, SetupItem, SetupSnapshot } from "./api/types";
import type { OpponentData, OpponentPreview } from "./opponents/model";
import { tidy } from "./opponents/model";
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
  previewAiOpponent: vi.fn(),
  quickCheckAiOpponent: vi.fn(),
  tableMatchView: vi.fn(),
  savedTableMatch: vi.fn(),
  startTableMatch: vi.fn(),
  logFrontendError: vi.fn(),
  listProjects: vi.fn(),
}));
const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", async (orig) => ({ ...(await orig<object>()), invoke }));
vi.mock("./api/client", async (orig) => {
  const actual = await orig<typeof import("./api/client")>();
  return { ...actual, api: mockApi };
});

import { App } from "./App";

type Opp = SetupItem<OpponentData>;
const base = demoSnapshot();
const decks: Deck[] = demoDecks.map((d) => ({ ...d, isDemo: true, createdAt: "", updatedAt: "" }));
const goodReport: DeckReport = { valid: true, size: 15, minSize: 15, maxSize: 40, elements: [], rules: [], problems: [] };
const health = base.resources.find((r) => r.name === "Health")!;
const preview = (patch: Partial<OpponentPreview> = {}): OpponentPreview => ({
  summary: ["Starts from Normal.", "Plays to win."],
  ruleGoals: [{ key: `keepAbove:${health.id}`, label: "Keep its Health above 0, and bring the opponent's down to it" }],
  warnings: [],
  ...patch,
});

let snap: SetupSnapshot;
beforeEach(() => {
  Object.values(mockApi).forEach((f) => f.mockReset());
  invoke.mockReset();
  localStorage.clear();
  snap = demoSnapshot();
  mockApi.getAppInfo.mockResolvedValue(info);
  mockApi.getConfig.mockResolvedValue(config);
  mockApi.currentProject.mockResolvedValue(projectView);
  mockApi.getSetup.mockImplementation(async () => snap);
  mockApi.listCards.mockResolvedValue(demoCards());
  mockApi.listDecks.mockResolvedValue(decks);
  mockApi.checkDeck.mockResolvedValue(goodReport);
  mockApi.customEffectReport.mockResolvedValue({ dependencies: [], warnings: [] });
  mockApi.testMatchView.mockResolvedValue(null);
  mockApi.tableMatchView.mockResolvedValue(null);
  mockApi.savedTableMatch.mockResolvedValue(null);
  mockApi.listTestReplays.mockResolvedValue([]);
  mockApi.previewAiOpponent.mockResolvedValue(preview());
  mockApi.reorderSetupItems.mockResolvedValue(undefined);
  mockApi.logFrontendError.mockResolvedValue(undefined);
  // Saving stores the item in the snapshot, as the core would.
  mockApi.saveSetupItem.mockImplementation(async (_kind: string, item: { id: string | null; name: string; data: OpponentData }) => {
    const id = item.id ?? "new-opponent";
    const saved: Opp = { ...(snap.aiOpponents[0] as Opp), id, name: item.name, data: item.data, isDemo: false };
    snap = { ...snap, aiOpponents: [...snap.aiOpponents.filter((o) => o.id !== id), saved] };
    return saved;
  });
  mockApi.deleteSetupItem.mockImplementation(async (_kind: string, id: string) => {
    snap = { ...snap, aiOpponents: snap.aiOpponents.filter((o) => o.id !== id) };
  });
});

function go(path: string) {
  window.location.hash = path;
  render(<App />);
}

describe("AI Opponents list", () => {
  it("has its own sidebar entry and lists the built-in levels and the game's opponents", async () => {
    go("#/opponents");
    const list = await screen.findByLabelText("Computer opponents");
    expect(screen.getByRole("link", { name: "AI Opponents" })).toBeInTheDocument();
    expect(within(list).getByText("Easy")).toBeInTheDocument();
    expect(within(list).getByText("Normal")).toBeInTheDocument();
    expect(within(list).getByText("Fire Devotee")).toBeInTheDocument();
    expect(within(list).getByText("Tutorial Bot")).toBeInTheDocument();
  });

  it("starts a new opponent from a ready-made style or one of the game's own", async () => {
    const user = userEvent.setup();
    go("#/opponents");
    await screen.findByLabelText("Computer opponents");
    await user.click(screen.getByRole("button", { name: "New opponent" }));
    await user.selectOptions(screen.getByLabelText("Start from"), "Rusher");
    expect(screen.getByLabelText("Name")).toHaveValue("Rusher");
    await user.selectOptions(screen.getByLabelText("Start from"), "Fire Devotee");
    expect(screen.getByLabelText("Name")).toHaveValue("Fire Devotee (copy)");
    await user.clear(screen.getByLabelText("Name"));
    await user.type(screen.getByLabelText("Name"), "Ash");
    await user.selectOptions(screen.getByLabelText("Start from"), "Rusher");
    expect(screen.getByLabelText("Name")).toHaveValue("Ash");
    await user.click(screen.getByRole("button", { name: "Create and open" }));
    await waitFor(() => expect(mockApi.saveSetupItem).toHaveBeenCalled());
    const [, item] = mockApi.saveSetupItem.mock.lastCall!;
    expect(item).toMatchObject({ id: null, name: "Ash", data: { base: "normal", win: "playToWin", style: { aggression: 1.8 } } });
  });

  it("saves what is in the editor as a new opponent and opens that one", async () => {
    const user = userEvent.setup();
    const devotee = snap.aiOpponents.find((o) => o.name === "Fire Devotee")!;
    go(`#/opponents/${devotee.id}`);
    await user.click(await screen.findByRole("button", { name: "Save as new" }));
    expect(await screen.findByText(/You are editing the new one now/)).toBeInTheDocument();
    expect(mockApi.saveSetupItem.mock.lastCall![1]).toMatchObject({ id: null, name: "Fire Devotee (copy)" });
    expect(window.location.hash).toBe("#/opponents/new-opponent");
    expect(await screen.findByDisplayValue("Fire Devotee (copy)")).toBeInTheDocument();
  });

  it("copies opponents from another project and says what was left out", async () => {
    const user = userEvent.setup();
    mockApi.listProjects.mockResolvedValue([
      { path: "C:/Projects/Alpha", summary: projectView.summary, error: null },
      { path: "C:/Projects/Beta", summary: { ...projectView.summary, id: "p2", name: "Beta" }, error: null },
    ]);
    invoke.mockImplementation(async (cmd: string) =>
      cmd === "other_project_opponents" ? [{ id: "x", name: "Healer", description: "Heals." }, { id: "y", name: "Miser", description: "" }] : [{ id: "n", name: "Healer", leftOut: ['Goals: this game has no "Rage"'] }],
    );
    go("#/opponents");
    await user.click(await screen.findByRole("button", { name: "Copy from another project" }));
    const project = screen.getByLabelText("Project");
    await waitFor(() => expect(within(project).getByText("Beta")).toBeInTheDocument());
    expect(within(project).queryByText("Alpha")).not.toBeInTheDocument();
    await user.selectOptions(project, "Beta");
    await user.click(await screen.findByRole("checkbox", { name: "Miser" }));
    await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Copy" }));
    expect(await screen.findByText('Goals: this game has no "Rage"')).toBeInTheDocument();
    expect(invoke).toHaveBeenCalledWith("copy_opponents", { path: "C:/Projects/Beta", ids: ["x"] });
  });

  it("makes a new opponent from a built-in level and opens it", async () => {
    const user = userEvent.setup();
    go("#/opponents");
    await screen.findByLabelText("Computer opponents");
    await user.click(screen.getByRole("button", { name: "New opponent" }));
    await user.type(screen.getByLabelText("Name"), "Super Healer");
    await user.selectOptions(screen.getByLabelText("Start from"), "easy");
    await user.click(screen.getByRole("button", { name: "Create and open" }));
    await waitFor(() => expect(mockApi.saveSetupItem).toHaveBeenCalled());
    const [kind, item] = mockApi.saveSetupItem.mock.lastCall!;
    expect(kind).toBe("aiOpponent");
    expect(item).toMatchObject({ id: null, name: "Super Healer", data: { base: "easy", win: "playToWin" } });
    expect(await screen.findByRole("heading", { name: "Super Healer" })).toBeInTheDocument();
  });

  it("reorders and deletes opponents after asking", async () => {
    const user = userEvent.setup();
    go("#/opponents");
    await screen.findByLabelText("Computer opponents");
    await user.click(screen.getByRole("button", { name: "Move Tutorial Bot up" }));
    const [devotee, bot] = snap.aiOpponents;
    expect(mockApi.reorderSetupItems).toHaveBeenCalledWith("aiOpponent", [bot.id, devotee.id]);
    const row = screen.getByText("Tutorial Bot").closest("li")!;
    await user.click(within(row).getByRole("button", { name: "Delete" }));
    await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Delete" }));
    expect(mockApi.deleteSetupItem).toHaveBeenCalledWith("aiOpponent", bot.id, true);
    expect(await screen.findByText('Deleted "Tutorial Bot".')).toBeInTheDocument();
  });
});

describe("AI Opponent editor", () => {
  it("shows the live summary and warnings from the core", async () => {
    const devotee = snap.aiOpponents[0];
    mockApi.previewAiOpponent.mockResolvedValue(preview({ summary: ["Starts from Normal.", "Loves Fire cards."], warnings: ["It plays for its own goals but has none yet."] }));
    go(`#/opponents/${devotee.id}`);
    const summary = await screen.findByLabelText("Summary");
    expect(await within(summary).findByText("Loves Fire cards.")).toBeInTheDocument();
    expect(within(summary).getByText("It plays for its own goals but has none yet.")).toBeInTheDocument();
    expect(mockApi.previewAiOpponent).toHaveBeenCalledWith("Fire Devotee", expect.objectContaining({ base: "normal" }));
  });

  it("edits winning, goals, staged goals, mistakes, handicaps and deck, then saves", async () => {
    const user = userEvent.setup();
    const bot = snap.aiOpponents[1];
    go(`#/opponents/${bot.id}`);
    await screen.findByRole("heading", { name: "Tutorial Bot" });
    const save = screen.getByRole("button", { name: "Save" });
    expect(save).toBeDisabled();

    await user.click(screen.getByRole("radio", { name: /Play to win/ }));
    await user.click(screen.getByRole("button", { name: "Add goal" }));
    await user.clear(screen.getByLabelText("Goal 1 value"));
    await user.type(screen.getByLabelText("Goal 1 value"), "30");
    await user.click(screen.getByRole("button", { name: "Add staged goal" }));
    await user.click(screen.getByRole("button", { name: "Add checkpoint" }));
    await user.clear(screen.getByLabelText("Staged goal 1 checkpoint 2 value"));
    await user.type(screen.getByLabelText("Staged goal 1 checkpoint 2 value"), "100");
    await user.selectOptions(screen.getByLabelText("Staged goal 1 if missed"), "switchToWinning");
    await user.click(screen.getByRole("checkbox", { name: "Makes mistakes" }));
    await user.type(screen.getByLabelText("Health at the start"), "5");
    await user.type(screen.getByLabelText("Extra cards each turn"), "1");
    await user.click(screen.getByRole("radio", { name: "Always play this deck" }));
    await user.selectOptions(screen.getByLabelText("Its deck"), decks[2].id);
    expect(screen.getByText("Unsaved changes")).toBeInTheDocument();
    await user.click(save);

    await waitFor(() => expect(mockApi.saveSetupItem).toHaveBeenCalled());
    const [, item] = mockApi.saveSetupItem.mock.lastCall!;
    expect(item.id).toBe(bot.id);
    const d = item.data as OpponentData;
    expect(d.win).toBe("playToWin");
    expect(d.goals).toEqual([expect.objectContaining({ type: "reach", resourceId: base.resources[0].id, value: 30 })]);
    expect(d.staged?.[0]).toMatchObject({ ifMissed: "switchToWinning", checkpoints: [{ round: 5, value: 30 }, { round: 10, value: 100 }] });
    expect(d.mistakes?.on).toBe(false);
    expect(d.handicap).toEqual({ start: { [health.id]: 5 }, cardsPerTurn: 1 });
    expect(d.deck).toEqual({ type: "always", deckId: decks[2].id });
    expect(await screen.findByText("Saved.")).toBeInTheDocument();
  });

  it("turns off and reweighs goals read from the rules", async () => {
    const user = userEvent.setup();
    const devotee = snap.aiOpponents[0];
    go(`#/opponents/${devotee.id}`);
    const label = preview().ruleGoals[0].label;
    await screen.findByText(label);
    await user.selectOptions(screen.getByLabelText(`${label} importance`), "2");
    await user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(mockApi.saveSetupItem).toHaveBeenCalled());
    expect(mockApi.saveSetupItem.mock.lastCall![1].data.ruleGoals).toEqual([{ key: preview().ruleGoals[0].key, weight: 2 }]);
  });

  it("asks before leaving with unsaved changes", async () => {
    const user = userEvent.setup();
    const devotee = snap.aiOpponents[0];
    go(`#/opponents/${devotee.id}`);
    await user.type(await screen.findByLabelText("Description"), "!");
    await user.click(screen.getByRole("button", { name: "Back to AI Opponents" }));
    const dialog = screen.getByRole("dialog");
    expect(within(dialog).getByText("Leave without saving?")).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Leave" }));
    expect(await screen.findByLabelText("Computer opponents")).toBeInTheDocument();
  });

  it("edits the advanced settings and talk lines, then saves them", async () => {
    const user = userEvent.setup();
    const bot = snap.aiOpponents[1];
    const fire = base.elements.find((e) => e.name === "Fire")!;
    const ember = demoCards().find((c) => c.name === "Ember Scout")!;
    go(`#/opponents/${bot.id}`);
    await screen.findByRole("heading", { name: "Tutorial Bot" });
    // Play style: set, then reset one slider back to the base skill.
    fireEvent.change(screen.getByLabelText("Aggression"), { target: { value: "1.6" } });
    fireEvent.change(screen.getByLabelText("Caution"), { target: { value: "0.2" } });
    await user.click(screen.getByRole("button", { name: "Reset Caution to base skill" }));
    await user.selectOptions(screen.getByLabelText("Thinks about your reply"), "full");
    await user.selectOptions(screen.getByLabelText("Mulligan"), "picky");
    await user.selectOptions(screen.getByLabelText("Keep cards: add a card"), ember.id);
    await user.selectOptions(screen.getByLabelText("Uses response cards"), "never");
    await user.click(within(screen.getByRole("group", { name: "Favorite cards: Elements" })).getByLabelText("Fire"));
    await user.selectOptions(screen.getByLabelText("Pause between moves"), "custom");
    // A talk rule: when one of its Fire cards is destroyed.
    // The demo's Tutorial Bot already has three talk rules; add a fourth.
    expect(screen.getByLabelText("Talk rule 3 line 1")).toHaveValue("Well played! You've got the hang of it.");
    await user.click(screen.getByRole("button", { name: "Add talk rule" }));
    const rule = screen.getByLabelText("Talk rule 4");
    await user.selectOptions(within(rule).getByLabelText("Talk rule 4 when"), "cardDestroyed");
    await user.selectOptions(within(rule).getByLabelText("Talk rule 4 whose"), "me");
    await user.click(within(screen.getByRole("group", { name: "Talk rule 4 cards: Elements" })).getByLabelText("Fire"));
    await user.type(within(rule).getByLabelText("Talk rule 4 line 1"), "The flame endures!");
    await user.click(within(rule).getByRole("button", { name: "Add line" }));
    await user.type(within(rule).getByLabelText("Talk rule 4 line 2"), "Embers rise.");
    fireEvent.change(within(rule).getByLabelText("Talk rule 4 chance"), { target: { value: "0.5" } });
    await user.click(screen.getByRole("button", { name: "Save" }));

    await waitFor(() => expect(mockApi.saveSetupItem).toHaveBeenCalled());
    const d = mockApi.saveSetupItem.mock.lastCall![1].data as OpponentData;
    expect(d.style).toEqual({ aggression: 1.6 });
    expect(d.thinking).toEqual({ lookAhead: 1, reply: "full" });
    expect(d.mulligan).toBe("picky");
    expect(d.opening).toEqual({ keepCards: [ember.id] });
    expect(d.responses).toEqual({ uses: "never" });
    expect(d.cards?.favorite).toEqual({ elementIds: [fire.id] });
    expect(d.pacing).toEqual({ pace: "custom", pauseMs: 1500 });
    expect(d.talk).toHaveLength(4);
    expect(d.talk![3]).toEqual({ when: { type: "cardDestroyed", whose: "me", cards: { elementIds: [fire.id] } }, lines: ["The flame endures!", "Embers rise."], chance: 0.5 });
  });

  it("drops empty handicap entries and default rule weights before saving", () => {
    const d = tidy({ base: "normal", handicap: { start: { a: 0 }, perTurn: {}, startCards: 0, fromRound: 1 }, ruleGoals: [{ key: "k", weight: 1 }], suggestedDeckId: "" });
    expect(d.handicap).toBeUndefined();
    expect(d.ruleGoals).toBeUndefined();
    expect("suggestedDeckId" in d).toBe(false);
  });
});

describe("opponent picker in the test bench", () => {
  it("lists hidden opponents, switches to the opponent's own deck and starts with it", async () => {
    const user = userEvent.setup();
    const bot = snap.aiOpponents[1] as Opp;
    snap = { ...snap, aiOpponents: [snap.aiOpponents[0], { ...bot, data: { ...bot.data, hidden: true, deck: { type: "always", deckId: decks[3].id }, handicap: { start: { [health.id]: 5 } } } }] };
    mockApi.startTestMatch.mockReturnValue(new Promise(() => {}));
    go("#/bench");
    await screen.findByLabelText("Player 1 setup");
    await user.selectOptions(screen.getByLabelText("Player 1 deck"), decks[0].id);
    await user.selectOptions(screen.getByLabelText("Player 2 deck"), decks[2].id);
    await user.selectOptions(screen.getByLabelText("Player 2 is played by"), `opp:${bot.id}`);
    expect(screen.getByLabelText("Player 2 deck")).toHaveValue(decks[3].id);
    expect(screen.getByText(/Handicap: \+5 Health at the start\./)).toBeInTheDocument();
    expect(screen.getByText(/Always plays “Air demo deck”/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Start match" }));
    await waitFor(() => expect(mockApi.startTestMatch).toHaveBeenCalled());
    const sent = mockApi.startTestMatch.mock.lastCall![0];
    expect(sent.opponents).toEqual([null, bot.id]);
    expect(sent.seats).toEqual([]);
  });
});

describe("trying an opponent out", () => {
  it("runs a quick check on the saved opponent and shows how it went", async () => {
    const user = userEvent.setup();
    const devotee = snap.aiOpponents[0];
    mockApi.quickCheckAiOpponent.mockResolvedValue({
      name: "Fire Devotee",
      against: "Easy",
      games: 10,
      wins: 7,
      losses: 3,
      draws: 0,
      unfinished: 0,
      averageRounds: 8.4,
      goals: [{ label: "Reach 30 Health", met: 0 }],
      checkpoints: [{ label: "Health: 25 by round 5", met: 6 }],
      problems: [],
    });
    go(`#/opponents/${devotee.id}`);
    const panel = await screen.findByLabelText("Try it out");
    await user.selectOptions(within(panel).getByLabelText("Its deck for trying out"), decks[0].id);
    await user.selectOptions(within(panel).getByLabelText("Other side's deck"), decks[1].id);
    // Not with unsaved changes.
    await user.type(screen.getByLabelText("Description"), "!");
    expect(within(panel).getByRole("button", { name: "Quick check" })).toBeDisabled();
    expect(within(panel).getByText("Save your changes first.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Save" }));
    await user.click(await within(panel).findByRole("button", { name: "Quick check" }));
    expect(mockApi.quickCheckAiOpponent).toHaveBeenCalledWith({ opponentId: devotee.id, opponentDeckId: decks[0].id, against: "easy", againstDeckId: decks[1].id, games: 10 });
    const results = await within(panel).findByLabelText("Quick check results");
    expect(results).toHaveTextContent("Against Easy: 7 won, 3 lost of 10. Matches lasted 8.4 rounds on average.");
    expect(within(results).getByText("Reach 30 Health").closest("tr")).toHaveTextContent("0 of 10");
    expect(within(results).getByText("Health: 25 by round 5").closest("tr")).toHaveTextContent("6 of 10");
    expect(within(results).getByText(/never met may need cards/)).toBeInTheDocument();
  });

  it("watches a match against the computer on the test bench", async () => {
    const user = userEvent.setup();
    const devotee = snap.aiOpponents[0];
    mockApi.startTestMatch.mockReturnValue(new Promise(() => {}));
    go(`#/opponents/${devotee.id}`);
    const panel = await screen.findByLabelText("Try it out");
    await user.selectOptions(within(panel).getByLabelText("Its deck for trying out"), decks[0].id);
    await user.selectOptions(within(panel).getByLabelText("Other side's deck"), decks[2].id);
    await user.selectOptions(within(panel).getByLabelText("Against"), "normal");
    await user.click(within(panel).getByRole("button", { name: "Watch a match" }));
    await waitFor(() => expect(mockApi.startTestMatch).toHaveBeenCalled());
    const sent = mockApi.startTestMatch.mock.lastCall![0];
    expect(sent.seats).toEqual([{ ai: "normal" }, {}]);
    expect(sent.opponents).toEqual([null, devotee.id]);
    expect(window.location.hash).toBe("#/bench");
  });

  it("plays against it in Game Studio", async () => {
    const user = userEvent.setup();
    const devotee = snap.aiOpponents[0];
    mockApi.startTableMatch.mockReturnValue(new Promise(() => {}));
    go(`#/opponents/${devotee.id}`);
    const panel = await screen.findByLabelText("Try it out");
    await user.selectOptions(within(panel).getByLabelText("Its deck for trying out"), decks[0].id);
    await user.selectOptions(within(panel).getByLabelText("Other side's deck"), decks[2].id);
    await user.click(within(panel).getByRole("button", { name: "Play against it" }));
    await waitFor(() => expect(mockApi.startTableMatch).toHaveBeenCalled());
    const sent = mockApi.startTableMatch.mock.lastCall![0];
    expect(sent.opponents).toEqual([null, devotee.id]);
    expect(sent.developer).toBe(false);
  });
});
