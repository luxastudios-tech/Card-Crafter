import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { config, info, projectView } from "./test/fixtures";
import type { Deck, PublishCheck, PublishRequest, PublishScreen, PublisherKeyInfo } from "./api/types";

const mockApi = vi.hoisted(() => ({
  getAppInfo: vi.fn(),
  getConfig: vi.fn(),
  currentProject: vi.fn(),
  publishDefaults: vi.fn(),
  checkPublish: vi.fn(),
  createPublisherKey: vi.fn(),
  renamePublisher: vi.fn(),
  backupPublisherKey: vi.fn(),
  restorePublisherKey: vi.fn(),
  publishGame: vi.fn(),
  standaloneInfo: vi.fn(),
  standaloneZipName: vi.fn(),
  exportStandalone: vi.fn(),
  listDecks: vi.fn(),
  listAssets: vi.fn(),
  logFrontendError: vi.fn(),
}));

vi.mock("./api/client", async (orig) => {
  const actual = await orig<typeof import("./api/client")>();
  return { ...actual, api: mockApi };
});
const mockDialogs = vi.hoisted(() => ({
  saveGame: vi.fn(),
  saveKeyBackup: vi.fn(),
  pickKeyBackup: vi.fn(),
  pickFiles: vi.fn(),
  pickGame: vi.fn(),
  saveStandalone: vi.fn(),
}));
vi.mock("./api/dialogs", () => ({ dialogs: mockDialogs }));

import { App } from "./App";

const key = (over: Partial<PublisherKeyInfo> = {}): PublisherKeyInfo => ({
  name: "Test Studio",
  publicKey: "pk",
  fingerprint: "abcd-ef01-2345-6789",
  createdAt: "2026-12-08T00:00:00Z",
  backedUpAt: null,
  ...over,
});

const request = (over: Partial<PublishRequest> = {}): PublishRequest => ({
  gameId: "me.five-realms",
  name: "Five Realms",
  version: "1.0.0",
  description: "",
  decks: ["d1"],
  deckMode: "premade",
  coverAssetId: null,
  ...over,
});

const screenData = (k: PublisherKeyInfo | null): PublishScreen => ({
  defaults: { request: request(), gameId: "me.five-realms", gameIdEditable: true, previousVersion: null, lastPublishedAt: null, lastPackageHash: null },
  key: k,
});

const check = (over: Partial<PublishCheck> = {}): PublishCheck => ({
  errors: [],
  warnings: [],
  cards: 40,
  decks: 1,
  assets: 3,
  effects: 0,
  gameId: "me.five-realms",
  hasKey: true,
  ...over,
});

const deck = (id: string, name: string): Deck => ({ id, name, description: "", isDemo: false, cards: [], createdAt: "", updatedAt: "" });

beforeEach(() => {
  Object.values(mockApi).forEach((f) => f.mockReset());
  Object.values(mockDialogs).forEach((f) => f.mockReset());
  mockApi.getAppInfo.mockResolvedValue(info);
  mockApi.getConfig.mockResolvedValue(config);
  mockApi.currentProject.mockResolvedValue(projectView);
  mockApi.publishDefaults.mockResolvedValue(screenData(key()));
  mockApi.checkPublish.mockResolvedValue(check());
  mockApi.listDecks.mockResolvedValue([deck("d1", "Fire Deck"), deck("d2", "Water Deck")]);
  mockApi.listAssets.mockResolvedValue([]);
  mockApi.standaloneInfo.mockResolvedValue({ available: true, platform: "windows", playerPath: "C:/CardForge/player/cardforge-player.exe" });
  mockApi.logFrontendError.mockResolvedValue(undefined);
});

async function openPublish() {
  window.location.hash = "#/publish";
  render(<App />);
  await screen.findByRole("heading", { name: "Publish game", level: 1 });
  await screen.findByLabelText("Publish check");
}

describe("publish", () => {
  it("is in the navigation", async () => {
    window.location.hash = "#/";
    render(<App />);
    expect(await screen.findByRole("link", { name: "Publish" })).toBeInTheDocument();
  });

  it("makes a publisher key first and blocks publishing until then", async () => {
    const user = userEvent.setup();
    mockApi.publishDefaults.mockResolvedValue(screenData(null));
    mockApi.checkPublish.mockResolvedValue(check({ hasKey: false, warnings: ["a publisher key is made the first time you publish"] }));
    mockApi.createPublisherKey.mockResolvedValue(key());
    await openPublish();
    expect(screen.getByRole("button", { name: "Publish to the project's exports folder" })).toBeDisabled();
    await user.type(screen.getByLabelText("Publisher name"), "Test Studio");
    await user.click(screen.getByRole("button", { name: "Make my publisher key" }));
    expect(mockApi.createPublisherKey).toHaveBeenCalledWith("Test Studio");
    expect(await screen.findByText(/Back up your publisher key/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Publish to the project's exports folder" })).toBeEnabled();
  });

  it("warns until the key is backed up", async () => {
    const user = userEvent.setup();
    mockDialogs.saveKeyBackup.mockResolvedValue("/tmp/key.cfkey");
    mockApi.backupPublisherKey.mockResolvedValue(key({ backedUpAt: "2026-12-08T01:00:00Z" }));
    await openPublish();
    expect(screen.getByText(/Back up your publisher key/)).toBeInTheDocument();
    expect(screen.getByText("pk")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Back up key…" }));
    expect(mockApi.backupPublisherKey).toHaveBeenCalledWith("/tmp/key.cfkey");
    await vi.waitFor(() => expect(screen.queryByText(/Back up your publisher key/)).not.toBeInTheDocument());
  });

  it("lets the game id be chosen before the first publish", async () => {
    const user = userEvent.setup();
    await openPublish();
    const id = screen.getByLabelText(/Game id/);
    await user.clear(id);
    await user.type(id, "Studio.Realms");
    await vi.waitFor(() => expect((mockApi.checkPublish.mock.calls.at(-1)![0] as PublishRequest).gameId).toBe("studio.realms"));
  });

  it("lists problems from the core and blocks the publish", async () => {
    mockApi.checkPublish.mockResolvedValue(check({ errors: ['deck "Fire Deck" does not follow the deck rules: too few cards'] }));
    await openPublish();
    expect(await screen.findByText(/does not follow the deck rules/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Publish to the project's exports folder" })).toBeDisabled();
  });

  it("sends the deck choices to the check", async () => {
    const user = userEvent.setup();
    await openPublish();
    expect(screen.getByRole("checkbox", { name: "Fire Deck" })).toBeChecked();
    mockApi.checkPublish.mockClear();
    await user.click(screen.getByRole("checkbox", { name: "Water Deck" }));
    await user.click(screen.getByRole("radio", { name: /build their own/ }));
    await vi.waitFor(() => expect(mockApi.checkPublish).toHaveBeenCalled());
    const last = mockApi.checkPublish.mock.calls.at(-1)![0] as PublishRequest;
    expect(last.decks).toEqual(["d1", "d2"]);
    expect(last.deckMode).toBe("builder");
  });

  it("publishes and shows where the file went", async () => {
    const user = userEvent.setup();
    mockApi.publishGame.mockResolvedValue({
      path: "/p/exports/five-realms-1.0.0.cfgame",
      gameId: "me.five-realms",
      version: "1.0.0",
      packageHash: "sha256:0123456789abcdef0123456789abcdef",
      publisher: key(),
      check: check(),
    });
    await openPublish();
    mockApi.publishDefaults.mockResolvedValue({
      ...screenData(key()),
      defaults: { ...screenData(key()).defaults, request: request({ version: "1.0.1" }), previousVersion: "1.0.0" },
    });
    await user.click(screen.getByRole("button", { name: "Publish to the project's exports folder" }));
    expect(mockApi.publishGame).toHaveBeenCalledWith(request(), null);
    expect(await screen.findByText(/five-realms-1.0.0.cfgame/)).toBeInTheDocument();
    expect(await screen.findByDisplayValue("1.0.1")).toBeInTheDocument();
    expect(screen.getByText(/Last published: 1.0.0/)).toBeInTheDocument();
  });

  it("packs the version just published as a standalone zip", async () => {
    const user = userEvent.setup();
    const file = "/p/exports/five-realms-1.0.0.cfgame";
    mockApi.publishGame.mockResolvedValue({ path: file, gameId: "me.five-realms", version: "1.0.0", packageHash: "sha256:0123456789abcdef0123456789abcdef", publisher: key(), check: check() });
    mockApi.standaloneZipName.mockResolvedValue("FiveRealms-1.0.0-windows.zip");
    mockDialogs.saveStandalone.mockResolvedValue("/out/FiveRealms-1.0.0-windows.zip");
    mockApi.exportStandalone.mockResolvedValue({ path: "/out/FiveRealms-1.0.0-windows.zip", program: "Five Realms.exe", gameId: "me.five-realms", version: "1.0.0", platform: "windows", size: 12 * 1024 * 1024 });
    await openPublish();
    expect(await screen.findByText(/one zip for Windows/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Pack the version just published…" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Publish to the project's exports folder" }));
    await user.click(await screen.findByRole("button", { name: "Pack the version just published…" }));
    expect(mockDialogs.saveStandalone).toHaveBeenCalledWith("FiveRealms-1.0.0-windows.zip");
    expect(mockApi.exportStandalone).toHaveBeenCalledWith(file, "/out/FiveRealms-1.0.0-windows.zip");
    expect(await screen.findByText("Five Realms.exe")).toBeInTheDocument();
    expect(screen.getByText(/12.0 MB/)).toBeInTheDocument();
  });

  it("packs any published game, and stops when a dialog is cancelled", async () => {
    const user = userEvent.setup();
    await openPublish();
    mockDialogs.pickGame.mockResolvedValue(null);
    await user.click(await screen.findByRole("button", { name: "Pack a published game…" }));
    expect(mockApi.standaloneZipName).not.toHaveBeenCalled();
    mockDialogs.pickGame.mockResolvedValue("/games/old.cfgame");
    mockApi.standaloneZipName.mockResolvedValue("Old-0.9.0-windows.zip");
    mockDialogs.saveStandalone.mockResolvedValue(null);
    await user.click(screen.getByRole("button", { name: "Pack a published game…" }));
    await vi.waitFor(() => expect(mockDialogs.saveStandalone).toHaveBeenCalledWith("Old-0.9.0-windows.zip"));
    expect(mockApi.exportStandalone).not.toHaveBeenCalled();
    mockApi.standaloneZipName.mockRejectedValue({ code: "validation", message: "the game's signature does not match" });
    await user.click(screen.getByRole("button", { name: "Pack a published game…" }));
    expect(await screen.findByText(/signature does not match/)).toBeInTheDocument();
  });

  it("says when Homebrew Player did not come with this copy", async () => {
    mockApi.standaloneInfo.mockResolvedValue({ available: false, platform: null, playerPath: null });
    await openPublish();
    expect(await screen.findByText(/standalone games can't be packed here/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Pack a published game…" })).not.toBeInTheDocument();
  });
});
