import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { GameRules, LimitedView, SetupSnapshot } from "./api/types";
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
  logFrontendError: vi.fn(),
  discardSavedTableMatch: vi.fn(),
}));
const mockPlayer = vi.hoisted(() => ({
  decks: vi.fn(),
  tournaments: vi.fn(),
  tournamentStart: vi.fn(),
  tournamentPick: vi.fn(),
  tournamentSaveDeck: vi.fn(),
  tournamentLeave: vi.fn(),
  startTournamentMatch: vi.fn(),
}));
vi.mock("./api/client", async (orig) => ({ ...(await orig<typeof import("./api/client")>()), api: mockApi }));
vi.mock("./player/api", async (orig) => ({ ...(await orig<typeof import("./player/api")>()), playerApi: mockPlayer }));

import { App } from "./App";
import { PlayerTournaments } from "./player/PlayerTournaments";
import { tidyProgression, usesOf } from "./progression/goals";
import { ordinal, roundName, tidyTournament, tournamentProblem, tournamentText } from "./progression/tournaments";
import type { TournamentRules, TournamentView, TournamentsState } from "./progression/tournamentTypes";

const cards = demoCards();
let stored: SetupSnapshot;
const cup: TournamentRules = {
  id: "cup",
  name: "Spring Cup",
  format: "bracket",
  players: 4,
  decks: "own",
  bestOf: 3,
  entry: { currency: "gem", amount: 5 },
  prizes: [
    { place: 1, rewards: [{ type: "title", title: "Champion" }] },
    { place: 4, rewards: [{ type: "currency", currency: "gem", amount: 2 }] },
  ],
};
const withCup = (t: TournamentRules = cup) => {
  stored = { ...stored, rules: { ...stored.rules, progression: { currencies: [{ id: "gem", currency: { name: "Gems", starting: 5 } as never }], tournaments: [t] } } };
};
const playing = (more: Partial<TournamentView> = {}): TournamentView => ({
  id: "cup",
  format: "bracket",
  decks: "own",
  bestOf: 3,
  players: ["", "Ada", "Rival 1", "Rival 2"],
  rounds: [
    [
      { sides: [0, 2], wins: [1, 0], games: 1 },
      { sides: [1, 3], wins: [0, 0], games: 0 },
    ],
  ],
  roundCount: 2,
  round: 0,
  standings: [],
  next: { rival: 2, score: [1, 0], game: 2 },
  ...more,
});
const state = (current?: TournamentView, history: TournamentsState["history"] = []): TournamentsState => ({ current, history });

beforeEach(() => {
  localStorage.clear();
  [...Object.values(mockApi), ...Object.values(mockPlayer)].forEach((f) => f.mockReset());
  stored = demoSnapshot();
  mockApi.getAppInfo.mockResolvedValue(info);
  mockApi.getConfig.mockResolvedValue(config);
  mockApi.currentProject.mockResolvedValue(projectView);
  mockApi.getSetup.mockImplementation(async () => structuredClone(stored));
  mockApi.listCards.mockResolvedValue(cards);
  mockApi.listAssets.mockResolvedValue([]);
  mockApi.listDecks.mockResolvedValue([{ id: "d1", name: "Starter", description: "", isDemo: false, cards: [], createdAt: "", updatedAt: "" }]);
  mockApi.saveRules.mockImplementation(async (rules: GameRules) => {
    stored = { ...stored, rules };
    return rules;
  });
  mockApi.logFrontendError.mockResolvedValue(undefined);
  mockPlayer.decks.mockResolvedValue([
    { id: "d1", name: "Starter", cards: [] },
    { id: "d2", name: "Mine", cards: [] },
  ]);
  mockPlayer.startTournamentMatch.mockResolvedValue({});
});

describe("tournaments in words", () => {
  it("names places, rounds and rules", () => {
    expect([1, 2, 3, 4, 11, 12, 13, 21, 22].map(ordinal)).toEqual(["1st", "2nd", "3rd", "4th", "11th", "12th", "13th", "21st", "22nd"]);
    expect([0, 1, 2, 3].map((r) => roundName("bracket", r, 4))).toEqual(["Round 1", "Quarterfinals", "Semifinals", "Final"]);
    expect(roundName("roundRobin", 2, 3)).toBe("Round 3");
    expect(tournamentText(cup)).toBe("Bracket, 4 players, best of 3, bring your own deck");
  });

  it("says why nobody could enter, and tidies what is unused", () => {
    const rules = demoSnapshot().rules;
    expect(tournamentProblem(rules, cup, 1)).toBeNull();
    expect(tournamentProblem(rules, cup, 0)).toMatch(/premade decks/);
    expect(tournamentProblem({ ...rules, packs: undefined } as GameRules, { ...cup, decks: "sealed" }, 1)).toMatch(/packs of a sealed event/);
    expect(tournamentProblem(rules, { ...cup, players: 3 }, 1)).toMatch(/only 3 places/);
    expect(tidyTournament({ ...cup, name: " Cup ", description: " ", easy: false, opponents: [], entry: { amount: 0 }, prizes: [] })).toEqual({ id: "cup", name: "Cup", format: "bracket", players: 4, decks: "own", bestOf: 3 });
    expect(tidyProgression({ tournaments: [] })).toBeUndefined();
    withCup();
    expect(usesOf(stored.rules, { currency: "gem" })).toEqual(['a prize of "Spring Cup"', 'the entry fee of "Spring Cup"']);
  });
});

describe("the creator's Tournaments tab", () => {
  it("makes one with a prize and saves it", async () => {
    window.history.pushState({}, "", "#/rewards");
    window.location.hash = "#/rewards";
    render(<App />);
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: "Tournaments" }));
    await user.click(screen.getByRole("button", { name: "Add a tournament" }));
    const box = screen.getByRole("group", { name: "Editing Tournament 1" });
    await user.selectOptions(within(box).getByLabelText("Format"), "roundRobin");
    expect(within(box).getByText(/The player plays 7 matches/)).toBeInTheDocument();
    await user.selectOptions(within(box).getByLabelText("A match is"), "3");
    await user.click(within(box).getByRole("button", { name: "Add a prize" }));
    await user.selectOptions(within(box).getByLabelText("Add a reward"), "title");
    await user.click(screen.getByRole("button", { name: "Save changes" }));
    await screen.findByText("Rewards saved.");
    const [t] = stored.rules.progression!.tournaments!;
    expect(t).toMatchObject({ name: "Tournament 1", format: "roundRobin", players: 8, decks: "own", bestOf: 3, prizes: [{ place: 1, rewards: [{ type: "title", title: "Champion" }] }] });
    expect(Object.keys(t)).not.toContain("entry");
  });
});

describe("tournaments in Homebrew Player", () => {
  it("shows prizes and the fee, enters, and starts the match with the chosen deck", async () => {
    withCup();
    mockPlayer.tournaments.mockResolvedValue(state(undefined, [{ id: "cup", name: "Spring Cup", place: 3, players: 4, at: "2026-01-02T00:00:00Z" }]));
    mockPlayer.tournamentStart.mockResolvedValue(state(playing()));
    const onPlay = vi.fn();
    render(<PlayerTournaments onPlay={onPlay} playerName="Kim" />);
    const user = userEvent.setup();
    const item = await screen.findByRole("listitem", { name: "Spring Cup" });
    expect(within(item).getByText("2nd to 4th")).toBeInTheDocument();
    expect(within(item).getByText("Costs 5 Gems")).toBeInTheDocument();
    expect(within(screen.getByRole("region", { name: "Past tournaments" })).getByText("3rd of 4")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Enter Spring Cup" }));
    expect(mockPlayer.tournamentStart).toHaveBeenCalledWith("cup");
    expect(await screen.findByLabelText("Next match")).toHaveTextContent("Semifinals: you against Rival 1, game 2. Best of 3: 1 to 0.");
    await user.selectOptions(screen.getByLabelText("Your deck"), "d2");
    await user.click(screen.getByRole("button", { name: "Play game 2" }));
    expect(mockPlayer.startTournamentMatch).toHaveBeenCalledWith("d2", null, "Kim");
    expect(onPlay).toHaveBeenCalled();
  });

  it("asks before leaving, and shows why something was refused", async () => {
    withCup();
    mockPlayer.tournaments.mockResolvedValue(state(playing()));
    mockPlayer.tournamentLeave.mockResolvedValue(state());
    mockPlayer.startTournamentMatch.mockRejectedValue(new Error("\"Mine\": too few cards"));
    render(<PlayerTournaments onPlay={() => undefined} />);
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: "Play game 2" }));
    expect(await screen.findByText(/too few cards/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Leave the tournament" }));
    expect(screen.getByText(/your entry fee is not given back/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Leave" }));
    expect(await screen.findByRole("button", { name: "Enter Spring Cup" })).toBeInTheDocument();
  });

  it("asks before a match ends another one that is not over", async () => {
    withCup();
    mockPlayer.tournaments.mockResolvedValue(state(playing()));
    mockPlayer.startTournamentMatch.mockRejectedValue({ code: "match_waiting", message: "you have a match that is not over yet" });
    const onPlay = vi.fn();
    render(<PlayerTournaments onPlay={onPlay} />);
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: "Play game 2" }));
    await user.click(within(await screen.findByRole("dialog", { name: "Start a new match?" })).getByRole("button", { name: "Cancel" }));
    expect(mockApi.discardSavedTableMatch).not.toHaveBeenCalled();
    expect(onPlay).not.toHaveBeenCalled();
    await user.click(await screen.findByRole("button", { name: "Play game 2" }));
    mockApi.discardSavedTableMatch.mockImplementation(async () => void mockPlayer.startTournamentMatch.mockResolvedValue({}));
    await user.click(await screen.findByRole("button", { name: "End it and start" }));
    expect(onPlay).toHaveBeenCalled();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("shows the result and the standings of a finished league", async () => {
    withCup({ ...cup, format: "roundRobin" });
    const standings = [1, 0, 2, 3].map((entrant, i) => ({ entrant, place: i + 1, won: 3 - i, lost: i, gamesWon: 6 - i, gamesLost: i }));
    mockPlayer.tournaments.mockResolvedValue(state(playing({ format: "roundRobin", standings, next: undefined, place: 2, roundCount: 3 })));
    render(<PlayerTournaments onPlay={() => undefined} />);
    expect(await screen.findByLabelText("Result")).toHaveTextContent("You finished 2nd of 4.");
    const rows = within(screen.getByRole("table", { name: "Standings" })).getAllByRole("row");
    expect(rows[2]).toHaveTextContent("2You21");
    expect(screen.getByRole("button", { name: "Back to the tournaments" })).toBeInTheDocument();
  });

  it("builds the deck of a sealed tournament from its own cards", async () => {
    withCup({ ...cup, decks: "sealed" });
    const event: LimitedView = { mode: "sealed", pool: [cards[0].id], deck: [], leaderId: null, freeCards: [], rivals: [], report: { valid: false, size: 0, problems: [] } } as unknown as LimitedView;
    mockPlayer.tournaments.mockResolvedValue(state(playing({ decks: "sealed", event })));
    const done = { ...event, deck: [{ cardId: cards[0].id, count: 1 }], report: { ...event.report, valid: true, size: 1 } };
    mockPlayer.tournamentSaveDeck.mockResolvedValue(state(playing({ decks: "sealed", event: done })));
    render(<PlayerTournaments onPlay={() => undefined} />);
    const user = userEvent.setup();
    expect(await screen.findByRole("button", { name: "Play game 2" })).toBeDisabled();
    expect(screen.queryByText("Play your rivals")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "End event" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Build it for me" }));
    expect(mockPlayer.tournamentSaveDeck).toHaveBeenCalledWith([], null, true);
    expect(screen.getByRole("button", { name: "Play game 2" })).toBeEnabled();
    await user.click(screen.getByRole("button", { name: "Play game 2" }));
    expect(mockPlayer.startTournamentMatch).toHaveBeenCalledWith(null, null, "");
  });
});
