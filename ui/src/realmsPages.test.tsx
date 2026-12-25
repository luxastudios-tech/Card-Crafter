// The pages that open over the tabs of the ready-drawn front end ("Realms"):
// campaign maps, runs, tournaments and statistics.
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { SetupSnapshot } from "./api/types";
import type { Campaign, CampaignView } from "./campaigns/types";
import type { TournamentRules, TournamentView } from "./progression/tournamentTypes";
import type { PlayerStats } from "./progression/types";
import type { CurrentView, Run, RunsView } from "./runs/types";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";

const mockApi = vi.hoisted(() => ({ getSetup: vi.fn(), listCards: vi.fn(), logFrontendError: vi.fn() }));
const mockPlayer = vi.hoisted(() => ({
  decks: vi.fn(),
  campaigns: vi.fn(),
  campaignStep: vi.fn(),
  startCampaignMatch: vi.fn(),
  runs: vi.fn(),
  runStep: vi.fn(),
  startRunMatch: vi.fn(),
  tournaments: vi.fn(),
  tournamentStart: vi.fn(),
  tournamentLeave: vi.fn(),
  startTournamentMatch: vi.fn(),
  stats: vi.fn(),
  clearStats: vi.fn(),
}));
vi.mock("./api/client", async (orig) => ({ ...(await orig<typeof import("./api/client")>()), api: mockApi }));
vi.mock("./player/api", async (orig) => ({ ...(await orig<typeof import("./player/api")>()), playerApi: mockPlayer }));
vi.mock("./routes/GameTable", async (orig) => ({ ...(await orig<typeof import("./routes/GameTable")>()), PlayTable: () => <p>The table</p> }));

import { HubContext, type Hub } from "./hub/context";
import { PlayerCampaigns } from "./player/PlayerCampaigns";
import { PlayerRuns } from "./player/PlayerRuns";
import { PlayerStatsScreen } from "./player/PlayerStats";
import { PlayerTournaments } from "./player/PlayerTournaments";

const cards = demoCards();
const base = demoSnapshot();
const health = base.resources.find((r) => r.name === "Health")!;
const tide: Campaign = {
  id: "tide",
  name: "The Tide",
  map: { id: "map", name: "Map" },
  stops: [
    { id: "sailor", name: "Sailor", x: 10, y: 50, size: 10, does: { type: "conversation", lines: [{ speaker: "Ada", text: "Ahoy" }] } },
    { id: "pirates", name: "Pirates", x: 50, y: 50, size: 10, after: [{ stop: "sailor" }], does: { type: "battle", deck: "d1" } },
  ],
};
const gauntlet: Run = { id: "g", name: "The Gauntlet", fights: 3, starters: ["d2"], foes: [{ deck: "d1" }], cards: [], cardOffers: 3, carry: { resource: health.id, afterWin: 0, restEvery: 2, rest: 50 }, prizes: [{ wins: 1, rewards: [{ type: "title", title: "Brave" }] }] } as unknown as Run;
const cup: TournamentRules = { id: "cup", name: "Spring Cup", format: "bracket", players: 4, decks: "own", bestOf: 1, prizes: [{ place: 1, rewards: [{ type: "title", title: "Champion" }] }] };
const snap = { ...base, rules: { ...base.rules, campaigns: { list: [tide], runs: [gauntlet] }, progression: { tournaments: [cup] } } } as unknown as SetupSnapshot;

const journey = (sailor: "open" | "done", more: Partial<CampaignView> = {}) => ({ id: "tide", campaign: "tide", started: sailor === "done", finished: false, money: [], packs: {}, bought: {}, stops: [{ id: "sailor", state: sailor }, { id: "pirates", state: sailor === "done" ? "open" : "locked" }], ...more }) as unknown as CampaignView;
const current = (more: Partial<CurrentView> = {}): CurrentView => ({ run: "g", wins: 1, deck: [{ cardId: cards[0].id, count: 2 }], leader: null, upgrades: [], kept: { resource: health.id, left: 12, full: 20 }, foe: "Pirate crew", boss: false, offer: null, canRemove: true, fighting: false, ...more });
const runs = (more: Partial<RunsView> = {}): RunsView => ({ current: null, ended: null, got: [], results: [], best: {}, money: [], starters: [{ id: "d2", name: "Sailors", cards: [] }], ...more });
const cupView = (more: Partial<TournamentView> = {}): TournamentView => ({ id: "cup", format: "bracket", decks: "own", bestOf: 1, players: ["", "Ada", "Bo", "Cy"], rounds: [[{ sides: [0, 2], wins: [0, 0], games: 0 }, { sides: [1, 3], wins: [0, 0], games: 0 }]], roundCount: 2, round: 0, standings: [], next: { rival: 2, score: [0, 0], game: 1 }, ...more });
const tally = (won: number, lost: number, drawn = 0) => ({ won, lost, drawn });
const stats = (more: Partial<PlayerStats> = {}): PlayerStats => ({ total: tally(3, 1), first: tally(2, 0), second: tally(1, 1), streak: 2, bestStreak: 3, turns: 32, damage: 0, decks: { d1: { ...tally(3, 1), name: "Fire deck" } }, opponents: { easy: { ...tally(3, 1), name: "Easy" } }, cards: { [cards[0].id]: { played: 5, matches: 4, won: 3 } }, recent: [{ at: "2026-12-20T10:00:00Z", outcome: "won", deck: "Fire deck", opponent: "Easy", turns: 8 }], ...more });

const hub = { back: vi.fn(), say: vi.fn(), go: vi.fn(), zoom: vi.fn() };
const show = (page: React.ReactNode) =>
  render(
    <HubContext.Provider value={{ ...hub, front: {}, snap, cards: new Map(cards.map((c) => [c.id, c])), gameName: "Realms", gameKey: "g", data: { decks: [], reports: {}, progress: null, shops: {}, runs: null }, driver: {}, profile: null, goods: [], rank: () => 0, tabs: [], stage: { width: 1920, height: 1080, scale: 0.5 }, busy: false } as unknown as Hub}>{page}</HubContext.Provider>,
  );
const afterMatch = async () => null;

beforeEach(() => {
  vi.clearAllMocks();
  localStorage.clear();
  mockApi.getSetup.mockResolvedValue(snap);
  mockApi.listCards.mockResolvedValue(cards);
  mockApi.logFrontendError.mockResolvedValue(undefined);
  mockPlayer.decks.mockResolvedValue([{ id: "p1", name: "My deck", cards: [], premade: false, missingCards: 0 }]);
});

describe("a campaign", () => {
  const page = <PlayerCampaigns gameId="g" gameName="Realms" only="tide" afterMatch={afterMatch} />;

  it("goes from the map to the next stop and back", async () => {
    const user = userEvent.setup();
    mockPlayer.campaigns.mockResolvedValue([journey("open")]);
    show(page);
    expect(await screen.findByRole("heading", { name: "The Tide" })).toBeInTheDocument();
    const side = screen.getByRole("region", { name: "Your journey" });
    expect(side).toHaveTextContent("0 of 2");
    expect(screen.getByRole("button", { name: "Pirates: battle, locked" })).toBeDisabled();
    await user.click(within(side).getByRole("button", { name: "Go on: Sailor" }));
    expect(screen.getByText("Ahoy")).toBeInTheDocument();
    // Back leads to the map first, then to the tab.
    await user.click(within(side).getByRole("button", { name: "Back to the map" }));
    await user.click(screen.getByRole("button", { name: "Back" }));
    expect(hub.back).toHaveBeenCalledTimes(1);
  });

  it("asks before starting over, and tells what went wrong", async () => {
    const user = userEvent.setup();
    mockPlayer.campaigns.mockResolvedValue([journey("done")]);
    mockPlayer.campaignStep.mockRejectedValue(new Error("Not today"));
    show(page);
    await user.click(await screen.findByRole("button", { name: "Start over" }));
    expect(mockPlayer.campaignStep).not.toHaveBeenCalled();
    await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Start over" }));
    await waitFor(() => expect(hub.say).toHaveBeenCalledWith("Not today"));
  });

  it("opens the table for a battle", async () => {
    const user = userEvent.setup();
    mockPlayer.campaigns.mockResolvedValue([journey("done")]);
    mockPlayer.startCampaignMatch.mockResolvedValue({});
    show(page);
    await user.click(await screen.findByRole("button", { name: "Go to Pirates" }));
    await user.click(screen.getByRole("button", { name: "Fight" }));
    expect(await screen.findByText("The table")).toBeInTheDocument();
  });
});

describe("a run", () => {
  const page = <PlayerRuns gameId="g" gameName="Realms" only="g" afterMatch={afterMatch} />;

  it("shows the prizes, then starts with the deck picked", async () => {
    const user = userEvent.setup();
    mockPlayer.runs.mockResolvedValue(runs());
    mockPlayer.runStep.mockResolvedValue(runs({ current: current({ wins: 0 }) }));
    show(page);
    expect(await screen.findByRole("region", { name: "Your run" })).toHaveTextContent("Brave");
    await user.click(screen.getByRole("button", { name: /Sailors/ }));
    expect(await screen.findByRole("heading", { name: "Pirate crew" })).toBeInTheDocument();
  });

  it("shows what carries over and the deck, and asks before giving up", async () => {
    const user = userEvent.setup();
    mockPlayer.runs.mockResolvedValue(runs({ current: current() }));
    show(page);
    const side = await screen.findByRole("region", { name: "Your run" });
    expect(side).toHaveTextContent("1 of 3");
    expect(side).toHaveTextContent("12 / 20");
    expect(side).toHaveTextContent(cards[0].name);
    await user.click(within(side).getByRole("button", { name: "Give up" }));
    await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Not now" }));
    expect(mockPlayer.runStep).not.toHaveBeenCalled();
  });
});

describe("tournaments", () => {
  it("enters one and plays its match with the deck picked", async () => {
    const user = userEvent.setup();
    const onPlay = vi.fn();
    mockPlayer.tournaments.mockResolvedValue({ history: [{ id: "cup", name: "Spring Cup", place: 2, players: 4, at: "2026-12-01T00:00:00Z" }] });
    mockPlayer.tournamentStart.mockResolvedValue({ current: cupView(), history: [] });
    mockPlayer.startTournamentMatch.mockResolvedValue({});
    show(<PlayerTournaments onPlay={onPlay} playerName="Sam" />);
    expect(await screen.findByRole("region", { name: "Past tournaments" })).toHaveTextContent("2nd");
    await user.click(screen.getByRole("button", { name: /^Enter/ }));
    await user.click(await screen.findByRole("button", { name: /Play the match/ }));
    await waitFor(() => expect(onPlay).toHaveBeenCalled());
    expect(mockPlayer.startTournamentMatch).toHaveBeenCalledWith("p1", null, "Sam");
  });

  it("asks before leaving", async () => {
    const user = userEvent.setup();
    mockPlayer.tournaments.mockResolvedValue({ current: cupView(), history: [] });
    mockPlayer.tournamentLeave.mockResolvedValue({ history: [] });
    show(<PlayerTournaments onPlay={() => {}} />);
    await user.click(await screen.findByRole("button", { name: "Leave the tournament" }));
    expect(mockPlayer.tournamentLeave).not.toHaveBeenCalled();
    await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Leave" }));
    expect(await screen.findByRole("heading", { name: "Tournaments" })).toBeInTheDocument();
  });

  it("shows the place at the end", async () => {
    mockPlayer.tournaments.mockResolvedValue({ current: cupView({ next: undefined, place: 1 }), history: [] });
    show(<PlayerTournaments onPlay={() => {}} />);
    expect(await screen.findByText("You won the tournament!")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Play/ })).toBeNull();
  });
});

describe("statistics", () => {
  it("says when there is nothing yet", async () => {
    mockPlayer.stats.mockResolvedValue(stats({ total: tally(0, 0), recent: [], cards: {} }));
    show(<PlayerStatsScreen />);
    expect(await screen.findByRole("heading", { name: "No finished matches yet" })).toBeInTheDocument();
  });

  it("shows the record in parts and clears it after a question", async () => {
    const user = userEvent.setup();
    mockPlayer.stats.mockResolvedValue(stats());
    mockPlayer.clearStats.mockResolvedValue(undefined);
    show(<PlayerStatsScreen />);
    expect(await screen.findByText("75%")).toBeInTheDocument();
    expect(screen.getByText("Played 5 times")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Decks" }));
    expect(screen.getByText("Fire deck")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Matches" }));
    expect(screen.getByText("against Easy")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /Clear my/ }));
    expect(mockPlayer.clearStats).not.toHaveBeenCalled();
    await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Clear them" }));
    await waitFor(() => expect(mockPlayer.clearStats).toHaveBeenCalled());
  });
});
