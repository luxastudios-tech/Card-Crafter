// The studio's Live updates screen.
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { config, info, projectView } from "./test/fixtures";
import { demoSnapshot } from "./test/demoSnapshot";
import type { LiveScreen, LiveSettings } from "./updates/types";

const mockApi = vi.hoisted(() => ({
  getAppInfo: vi.fn(),
  getConfig: vi.fn(),
  currentProject: vi.fn(),
  getSetup: vi.fn(),
  listCards: vi.fn(),
  listAssets: vi.fn(),
  liveScreen: vi.fn(),
  saveLiveSettings: vi.fn(),
  makeLiveStarter: vi.fn(),
  makeLiveFiles: vi.fn(),
  openLiveFolder: vi.fn(),
  testLiveAddress: vi.fn(),
  logFrontendError: vi.fn(),
}));
vi.mock("./api/client", async (orig) => ({ ...(await orig<typeof import("./api/client")>()), api: mockApi }));

import { App } from "./App";

const settings = (over: Partial<LiveSettings> = {}): LiveSettings => ({
  enabled: false,
  address: "",
  news: [],
  switches: {},
  checks: { atStart: true, again: true, newestOnly: false },
  sequence: 0,
  madeAt: null,
  madeOf: "",
  ...over,
});
const data = (over: Partial<LiveScreen> = {}): LiveScreen => ({ settings: settings(), version: null, blocked: "live updates are switched off", upToDate: false, folder: null, ...over });
const ready = (over: Partial<LiveScreen> = {}) => data({ settings: settings({ enabled: true, address: "https://g.pages.dev/" }), version: "1.1.0", blocked: null, ...over });

beforeEach(() => {
  Object.values(mockApi).forEach((f) => f.mockReset());
  mockApi.getAppInfo.mockResolvedValue(info);
  mockApi.getConfig.mockResolvedValue(config);
  mockApi.currentProject.mockResolvedValue(projectView);
  const snap = demoSnapshot();
  snap.rules = { ...snap.rules, live: { events: [{ id: "winter", name: "Winter Fair", dates: {}, banner: {} }] } };
  mockApi.getSetup.mockResolvedValue(snap);
  mockApi.listCards.mockResolvedValue([]);
  mockApi.listAssets.mockResolvedValue([]);
  mockApi.liveScreen.mockResolvedValue(data());
  mockApi.openLiveFolder.mockResolvedValue(undefined);
  mockApi.saveLiveSettings.mockImplementation((s: LiveSettings) => Promise.resolve(ready({ settings: s })));
  window.location.hash = "#/live-updates";
});

describe("Live updates", () => {
  it("shows the instructions to begin with, for each kind of site", async () => {
    const user = userEvent.setup();
    mockApi.makeLiveStarter.mockResolvedValue(data({ folder: "/p/exports/live-updates/upload-this-folder" }));
    render(<App />);
    const guide = await screen.findByRole("group", { name: "Setup instructions" });
    expect(within(guide).getByText("https://dash.cloudflare.com")).toBeInTheDocument();
    await user.click(within(guide).getByRole("button", { name: "Netlify" }));
    expect(within(guide).getByText("https://app.netlify.com/drop")).toBeInTheDocument();
    await user.type(screen.getByLabelText("Web address"), "g.pages.dev");
    await user.click(within(guide).getByRole("button", { name: "Make a starter folder" }));
    expect(mockApi.openLiveFolder).toHaveBeenCalled();
    expect(await within(guide).findByRole("button", { name: "Open the folder" })).toBeInTheDocument();
    expect(screen.getByLabelText("Web address")).toHaveValue("g.pages.dev");
    expect(screen.getByRole("button", { name: "Test my address" })).toBeDisabled();
  });

  it("saves what changed before it makes the files, and tests the address", async () => {
    const user = userEvent.setup();
    mockApi.liveScreen.mockResolvedValue(ready());
    render(<App />);
    await screen.findByText("Version 1.1.0 is ready to send.");
    expect(screen.queryByRole("group", { name: "Setup instructions" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Add news" }));
    await user.type(within(screen.getByRole("group", { name: "News 1" })).getByLabelText("Title"), "Hello");
    await user.selectOptions(screen.getByLabelText("Winter Fair"), "Switched off");
    await user.click(screen.getByLabelText("Online matches need the newest version"));
    mockApi.makeLiveFiles.mockResolvedValue({ folder: "/p/x", version: "1.1.0", files: 3, size: 2048 });
    mockApi.liveScreen.mockResolvedValue(ready({ settings: settings({ enabled: true, address: "https://g.pages.dev/", madeAt: "2026-12-28T00:00:00Z" }), folder: "/p/x", upToDate: true }));
    await user.click(screen.getByRole("button", { name: "Make the update files" }));
    expect(await screen.findByText(/3 files, 2.0 KB/)).toBeInTheDocument();
    const saved = mockApi.saveLiveSettings.mock.calls[0][0] as LiveSettings;
    expect(saved.news[0].title).toBe("Hello");
    expect(saved.switches).toEqual({ events: { winter: { state: "off" } } });
    expect(saved.checks).toEqual({ atStart: true, again: true, newestOnly: true });

    mockApi.testLiveAddress.mockRejectedValueOnce(new Error("The site still has older files."));
    await user.click(screen.getByRole("button", { name: "Test my address" }));
    expect(await screen.findByText("The site still has older files.")).toBeInTheDocument();
    mockApi.testLiveAddress.mockResolvedValue({ version: "1.1.0", size: 2048 });
    await user.click(screen.getByRole("button", { name: "Test my address" }));
    expect(await screen.findByText(/It works. Version 1.1.0/)).toBeInTheDocument();
  });

  it("says why no files can be made", async () => {
    mockApi.liveScreen.mockResolvedValue(ready({ blocked: "version 1.0.0 was published before live updates were on" }));
    render(<App />);
    expect(await screen.findByText(/published before live updates were on/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Make the update files" })).toBeDisabled();
  });
});
