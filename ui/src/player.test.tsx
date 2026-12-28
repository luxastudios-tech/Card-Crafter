import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { InstallCheck, InstalledGame, OpenedGame, PlayerInfo } from "./player/api";

const mockPlayer = vi.hoisted(() => ({
  changes: vi.fn(),
  changesSeen: vi.fn(),
  info: vi.fn(),
  terms: vi.fn(async (): Promise<unknown> => null),
  games: vi.fn(),
  checkFile: vi.fn(),
  install: vi.fn(),
  remove: vi.fn(),
  cover: vi.fn(),
  open: vi.fn(),
  current: vi.fn(),
  close: vi.fn(),
  decks: vi.fn(),
  saveDeck: vi.fn(),
  deleteDeck: vi.fn(),
}));
const mockPick = vi.hoisted(() => vi.fn());
vi.mock("./player/api", () => ({ playerApi: mockPlayer, pickGameFile: mockPick }));
// The table has its own tests; here it only has to show which game it plays.
vi.mock("./routes/GameTable", () => ({
  PlayTable: ({ projectId, header }: { projectId: string; header: React.ReactNode }) => (
    <div>
      {header}
      <p>Table for {projectId}</p>
    </div>
  ),
}));

import { api } from "./api/client";
import { demoSnapshot } from "./test/demoSnapshot";
import { PlayerApp } from "./player/PlayerApp";

const game = (over: Partial<InstalledGame> = {}): InstalledGame => ({
  id: "me.five-realms",
  name: "Five Realms",
  version: "1.0.0",
  description: "Five elements.",
  publisher: "Test Studio",
  publisherKey: "pk",
  fingerprint: "abcd-ef01",
  packageHash: "sha256:00",
  deckMode: "builder",
  premadeDecks: 2,
  cover: null,
  publishedAt: "2026-12-08T00:00:00Z",
  installedAt: "2026-12-08T00:00:00Z",
  ...over,
});
const info = (bundledGame: string | null = null): PlayerInfo => ({ version: "0.1.0", dataDir: "/d", logDir: "/l", bundledGame });
const opened = (g = game()): OpenedGame => ({ game: g, summary: { id: "proj-1", name: g.name } });
const checkOf = (action: InstallCheck["action"], version = "1.1.0"): InstallCheck => ({
  manifest: { id: "me.five-realms", name: "Five Realms", version, description: "", publisher: { name: "Test Studio", publicKey: "pk" }, publishedAt: "2026-12-08T00:00:00Z" },
  fingerprint: "abcd-ef01",
  packageHash: "sha256:11",
  action,
});

beforeEach(() => {
  Object.values(mockPlayer).forEach((f) => f.mockReset());
  mockPick.mockReset();
  mockPlayer.info.mockResolvedValue(info());
  mockPlayer.changes.mockResolvedValue({ versions: [], unseen: false });
  mockPlayer.current.mockResolvedValue(null);
  mockPlayer.games.mockResolvedValue([game()]);
  mockPlayer.close.mockResolvedValue(undefined);
});

describe("Homebrew Player", () => {
  it("lists installed games and opens one at the table", async () => {
    const user = userEvent.setup();
    mockPlayer.open.mockResolvedValue(opened());
    render(<PlayerApp />);
    const list = await screen.findByRole("list", { name: "Games" });
    expect(within(list).getByText("Five Realms")).toBeInTheDocument();
    await user.click(within(list).getByRole("button", { name: "Play" }));
    expect(mockPlayer.open).toHaveBeenCalledWith("me.five-realms");
    expect(await screen.findByText("Table for proj-1")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "← Library" }));
    expect(mockPlayer.close).toHaveBeenCalled();
    expect(await screen.findByRole("list", { name: "Games" })).toBeInTheDocument();
  });

  it("checks a game file before it updates the game", async () => {
    const user = userEvent.setup();
    mockPick.mockResolvedValue("/dl/five-realms-1.1.0.cfgame");
    mockPlayer.checkFile.mockResolvedValue(checkOf({ action: "update", from: "1.0.0" }));
    mockPlayer.install.mockResolvedValue(game({ version: "1.1.0" }));
    render(<PlayerApp />);
    await user.click(await screen.findByRole("button", { name: "Open a game file…" }));
    expect(await screen.findByText(/updates the game from version 1.0.0. Your own decks are kept/)).toBeInTheDocument();
    mockPlayer.games.mockResolvedValue([game({ version: "1.1.0" })]);
    await user.click(screen.getByRole("button", { name: "Update" }));
    expect(mockPlayer.install).toHaveBeenCalledWith("/dl/five-realms-1.1.0.cfgame");
    expect(await screen.findByText(/Version 1.1.0/)).toBeInTheDocument();
  });

  it("refuses a file from another publisher without an install button", async () => {
    const user = userEvent.setup();
    mockPick.mockResolvedValue("/dl/fake.cfgame");
    mockPlayer.checkFile.mockResolvedValue(checkOf({ action: "refused", reason: "it is signed by a different publisher" }));
    render(<PlayerApp />);
    await user.click(await screen.findByRole("button", { name: "Open a game file…" }));
    expect(await screen.findByText(/signed by a different publisher/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Install" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Update" })).not.toBeInTheDocument();
  });

  it("removes a game after asking", async () => {
    const user = userEvent.setup();
    mockPlayer.remove.mockResolvedValue(undefined);
    render(<PlayerApp />);
    await user.click(await screen.findByRole("button", { name: "Remove" }));
    expect(screen.getByText(/decks for it are kept/)).toBeInTheDocument();
    mockPlayer.games.mockResolvedValue([]);
    await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Remove" }));
    expect(mockPlayer.remove).toHaveBeenCalledWith("me.five-realms");
    expect(await screen.findByText(/No games yet/)).toBeInTheDocument();
  });

  it("opens straight into a bundled game, installing it first", async () => {
    mockPlayer.info.mockResolvedValue(info("/MyGame/me.five-realms-1.0.0.cfgame"));
    mockPlayer.checkFile.mockResolvedValue(checkOf({ action: "install" }, "1.0.0"));
    mockPlayer.install.mockResolvedValue(game());
    mockPlayer.open.mockResolvedValue(opened());
    render(<PlayerApp />);
    expect(await screen.findByText("Table for proj-1")).toBeInTheDocument();
    expect(mockPlayer.install).toHaveBeenCalledWith("/MyGame/me.five-realms-1.0.0.cfgame");
    // A standalone game has no library to go back to.
    expect(screen.queryByRole("button", { name: "← Library" })).not.toBeInTheDocument();
  });

  it("opens a bundled game that is already installed without installing again", async () => {
    mockPlayer.info.mockResolvedValue(info("/MyGame/me.five-realms-1.0.0.cfgame"));
    mockPlayer.checkFile.mockResolvedValue(checkOf({ action: "alreadyInstalled" }, "1.0.0"));
    mockPlayer.open.mockResolvedValue(opened());
    render(<PlayerApp />);
    expect(await screen.findByText("Table for proj-1")).toBeInTheDocument();
    expect(mockPlayer.install).not.toHaveBeenCalled();
  });

  it("opens the installed game when the bundled copy is older, but not another publisher's", async () => {
    mockPlayer.info.mockResolvedValue(info("/MyGame/me.five-realms-1.0.0.cfgame"));
    mockPlayer.checkFile.mockResolvedValue(checkOf({ action: "refused", reason: "version 1.0.0 is not newer" }, "1.0.0"));
    mockPlayer.games.mockResolvedValue([{ ...game(), publisherKey: "pk" }]);
    mockPlayer.open.mockResolvedValue(opened());
    const { unmount } = render(<PlayerApp />);
    expect(await screen.findByText("Table for proj-1")).toBeInTheDocument();
    expect(mockPlayer.install).not.toHaveBeenCalled();
    unmount();
    mockPlayer.games.mockResolvedValue([{ ...game(), publisherKey: "someone else" }]);
    render(<PlayerApp />);
    expect(await screen.findByText("version 1.0.0 is not newer")).toBeInTheDocument();
    expect(screen.queryByText("Table for proj-1")).toBeNull();
  });

  it("shows what an update brought once, then keeps it under What's new", async () => {
    mockPlayer.current.mockResolvedValue(opened());
    mockPlayer.changes.mockResolvedValue({ versions: [{ version: "1.1.0", from: "1.0.0", at: "2026-12-22T00:00:00Z", notes: [{ version: "1.1.0", at: "", text: "Foxes everywhere." }], cards: {} }], unseen: true });
    mockPlayer.changesSeen.mockResolvedValue(undefined);
    const setup = vi.spyOn(api, "getSetup").mockResolvedValue(demoSnapshot());
    const cards = vi.spyOn(api, "listCards").mockResolvedValue([]);
    render(<PlayerApp />);
    const d = await screen.findByRole("dialog", { name: "What's new in Five Realms 1.1.0" });
    expect(d).toHaveTextContent("Foxes everywhere.");
    await userEvent.click(within(d).getByRole("button", { name: "Continue" }));
    expect(mockPlayer.changesSeen).toHaveBeenCalled();
    expect(screen.queryByRole("dialog")).toBeNull();
    setup.mockRestore();
    cards.mockRestore();
  });
});
