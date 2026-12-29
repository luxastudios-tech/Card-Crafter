import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { OpenedGame } from "./player/api";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";
import { presetFrontEnd } from "./frontend/model";

const mockPlayer = vi.hoisted(() => ({
  changes: vi.fn(),
  info: vi.fn(),
  terms: vi.fn(async () => null),
  games: vi.fn(),
  open: vi.fn(),
  current: vi.fn(),
  close: vi.fn(),
  profile: vi.fn(),
  saveProfile: vi.fn(),
  packStatus: vi.fn(),
  quit: vi.fn(),
  decks: vi.fn(),
}));
vi.mock("./player/api", () => ({ playerApi: mockPlayer, pickGameFile: vi.fn() }));
const mockApi = vi.hoisted(() => ({ getSetup: vi.fn(), listCards: vi.fn(), logFrontendError: vi.fn() }));
vi.mock("./api/client", async (orig) => {
  const actual = await orig<typeof import("./api/client")>();
  return { ...actual, api: mockApi };
});
// The table and decks have their own tests; here they only show what they were asked for.
vi.mock("./routes/GameTable", () => ({
  PlayTable: ({ preset, defaultName }: { preset?: { mode?: string; opponent?: string }; defaultName?: string }) => (
    <p>
      Table, other side: {preset?.mode ?? "none"}, player: {defaultName}
    </p>
  ),
}));
vi.mock("./player/PlayerDecks", () => ({ PlayerDecks: () => <p>Player decks</p> }));

import { PlayerApp } from "./player/PlayerApp";

const snap = demoSnapshot();
const cards = demoCards();
const front = presetFrontEnd("classic", { profile: { titles: ["Champion"] } }, { ...snap.rules, packs: { enabled: false } }, []);
const opened: OpenedGame = {
  game: { id: "me.five-realms", name: "Five Realms", version: "1.0.0", description: "", publisher: "Test", publisherKey: "pk", fingerprint: "ab", packageHash: "h", deckMode: "builder", premadeDecks: 0, cover: null, publishedAt: "", installedAt: "" },
  summary: { id: "proj-1", name: "Five Realms" },
};

beforeEach(() => {
  Object.values(mockPlayer).forEach((f) => f.mockReset());
  mockPlayer.info.mockResolvedValue({ version: "0.1.0", dataDir: "/d", logDir: "/l", bundledGame: null });
  mockPlayer.changes.mockResolvedValue({ versions: [], unseen: false });
  mockPlayer.current.mockResolvedValue(opened);
  mockPlayer.close.mockResolvedValue(undefined);
  mockPlayer.games.mockResolvedValue([opened.game]);
  mockPlayer.profile.mockResolvedValue({ name: "Ada" });
  mockPlayer.saveProfile.mockImplementation(async (p) => p);
  mockApi.getSetup.mockResolvedValue({ ...snap, rules: { ...snap.rules, packs: { enabled: false }, frontEnd: front } });
  mockApi.listCards.mockResolvedValue(cards);
});

describe("Homebrew Player with a designed front end", () => {
  it("opens on the creator's home screen and plays against the computer", async () => {
    const user = userEvent.setup();
    render(<PlayerApp />);
    const home = await screen.findByRole("region", { name: "Home" });
    expect(within(home).getByRole("heading", { name: "Five Realms" })).toBeInTheDocument();
    expect(within(home).getByText("Ada")).toBeInTheDocument();
    await user.click(within(home).getByRole("button", { name: "Play" }));
    await user.click(within(await screen.findByRole("region", { name: "Play" })).getByRole("button", { name: "Against the computer" }));
    expect(await screen.findByText("Table, other side: computer, player: Ada")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "← Back" }));
    await user.click(within(screen.getByRole("region", { name: "Play" })).getByRole("button", { name: "Back" }));
    await user.click(within(await screen.findByRole("region", { name: "Home" })).getByRole("button", { name: "Decks" }));
    expect(screen.getByText("Player decks")).toBeInTheDocument();
  });

  it("saves the profile through the Player", async () => {
    const user = userEvent.setup();
    render(<PlayerApp />);
    await user.click(within(await screen.findByRole("region", { name: "Home" })).getByRole("button", { name: "Your profile" }));
    await user.selectOptions(screen.getByRole("combobox", { name: "Title" }), "Champion");
    await user.click(screen.getByRole("button", { name: "Save profile" }));
    expect(mockPlayer.saveProfile).toHaveBeenCalledWith(expect.objectContaining({ name: "Ada", title: "Champion" }));
  });

  it("goes back to the library", async () => {
    const user = userEvent.setup();
    render(<PlayerApp />);
    await screen.findByRole("region", { name: "Home" });
    await user.click(screen.getByRole("button", { name: "← Library" }));
    expect(mockPlayer.close).toHaveBeenCalled();
    expect(await screen.findByRole("list", { name: "Games" })).toBeInTheDocument();
  });

  it("keeps the plain screens when the front end is off", async () => {
    mockApi.getSetup.mockResolvedValue({ ...snap, rules: { ...snap.rules, frontEnd: { ...front, enabled: false } } });
    render(<PlayerApp />);
    expect(await screen.findByText(/Table, other side: none/)).toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "Home" })).not.toBeInTheDocument();
  });
});
