import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { AppConfig, Card, Deck, GuideSettings, SettingsPatch } from "./api/types";
import { config, info, projectView } from "./test/fixtures";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";

const mockApi = vi.hoisted(() => ({
  getAppInfo: vi.fn(),
  getConfig: vi.fn(),
  currentProject: vi.fn(),
  listProjects: vi.fn(),
  updateSettings: vi.fn(),
  removeRecent: vi.fn(),
  discoverEffects: vi.fn(),
  getSetup: vi.fn(),
  listCards: vi.fn(),
  listDecks: vi.fn(),
  logFrontendError: vi.fn(),
}));

vi.mock("./api/client", async (orig) => {
  const actual = await orig<typeof import("./api/client")>();
  return { ...actual, api: mockApi };
});
vi.mock("./api/dialogs", () => ({ dialogs: { pickFolder: vi.fn(), pickFiles: vi.fn(), pickProjectArchive: vi.fn(), saveProjectArchive: vi.fn() } }));

import { App } from "./App";

const withGuide = (guide?: GuideSettings): AppConfig => ({ ...config, ui: { ...config.ui, guide } });

function ownCard(n: number): Card {
  return { ...demoCards()[0], id: `own${n}`, name: `Mine ${n}`, isDemo: false };
}
const ownDeck = (id: string): Deck => ({ id, name: id, description: "", isDemo: false, cards: [], createdAt: "", updatedAt: "" });

beforeEach(() => {
  window.location.hash = "#/";
  Object.values(mockApi).forEach((f) => f.mockReset());
  mockApi.getAppInfo.mockResolvedValue(info);
  mockApi.getConfig.mockResolvedValue(withGuide(undefined));
  mockApi.currentProject.mockResolvedValue(null);
  mockApi.listProjects.mockResolvedValue([]);
  mockApi.discoverEffects.mockResolvedValue({ effects: [], conflicts: [] });
  mockApi.logFrontendError.mockResolvedValue(undefined);
  // Settings saves echo the patch back, like the core does.
  let saved = withGuide(undefined);
  mockApi.updateSettings.mockImplementation(async (patch: SettingsPatch) => {
    saved = { ...saved, ui: { ...saved.ui, guide: patch.guide ?? saved.ui.guide } };
    return saved;
  });
  mockApi.getSetup.mockResolvedValue(demoSnapshot());
  mockApi.listCards.mockResolvedValue(demoCards());
  mockApi.listDecks.mockResolvedValue([]);
});

const panel = () => screen.findByRole("complementary", { name: "Getting started guide" });

describe("getting started guide", () => {
  it("is offered on Home the first time and can be declined", async () => {
    const user = userEvent.setup();
    render(<App />);
    const invite = await screen.findByRole("region", { name: "Getting started" });
    await user.click(within(invite).getByRole("button", { name: "No thanks" }));
    expect(mockApi.updateSettings).toHaveBeenCalledWith({ guide: { status: "skipped", step: 0 } });
    expect(screen.queryByRole("region", { name: "Getting started" })).not.toBeInTheDocument();
    expect(screen.queryByRole("complementary", { name: "Getting started guide" })).not.toBeInTheDocument();
    // It can still be opened later from Home.
    await user.click(screen.getByRole("button", { name: "Open the getting started guide" }));
    expect(await panel()).toBeInTheDocument();
  });

  it("is not offered again once started, skipped or finished", async () => {
    mockApi.getConfig.mockResolvedValue(withGuide({ status: "finished", step: 0 }));
    render(<App />);
    await screen.findByRole("heading", { name: "Welcome to CardForge" });
    expect(screen.queryByRole("region", { name: "Getting started" })).not.toBeInTheDocument();
    expect(screen.queryByRole("complementary", { name: "Getting started guide" })).not.toBeInTheDocument();
  });

  it("starts at the first step, takes you there, and can be skipped from any step", async () => {
    const user = userEvent.setup();
    render(<App />);
    const invite = await screen.findByRole("region", { name: "Getting started" });
    await user.click(within(invite).getByRole("button", { name: "Start the guide" }));
    const p = await panel();
    expect(within(p).getByRole("heading", { name: "Make a project" })).toBeInTheDocument();
    expect(within(p).getByText(/step 1 of 8/)).toBeInTheDocument();

    await user.click(within(p).getByRole("button", { name: "Open Projects" }));
    expect(await screen.findByRole("heading", { name: "Projects" })).toBeInTheDocument();

    await user.click(within(p).getByRole("button", { name: "Next" }));
    expect(within(p).getByRole("heading", { name: "Add a resource" })).toBeInTheDocument();
    expect(within(p).getByText(/Open or create a project first/)).toBeInTheDocument();
    expect(mockApi.updateSettings).toHaveBeenLastCalledWith({ guide: { status: "active", step: 1 } });

    await user.click(within(p).getByRole("button", { name: "Skip the guide" }));
    expect(mockApi.updateSettings).toHaveBeenLastCalledWith({ guide: { status: "skipped", step: 1 } });
    await waitFor(() => expect(screen.queryByRole("complementary", { name: "Getting started guide" })).not.toBeInTheDocument());
  });

  it("folds into a small button and back", async () => {
    const user = userEvent.setup();
    mockApi.getConfig.mockResolvedValue(withGuide({ status: "active", step: 0 }));
    render(<App />);
    const p = await panel();
    await user.click(within(p).getByRole("button", { name: "Fold guide" }));
    expect(screen.queryByRole("complementary", { name: "Getting started guide" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Show the getting started guide" }));
    expect(await panel()).toBeInTheDocument();
    expect(mockApi.updateSettings).not.toHaveBeenCalled();
  });

  it("ticks steps off from the open project, ignoring demo content", async () => {
    mockApi.currentProject.mockResolvedValue(projectView);
    mockApi.getConfig.mockResolvedValue(withGuide({ status: "active", step: 1 }));
    render(<App />);
    const p = await panel();
    // The project step is done; the demo's resources don't count as the user's own.
    expect(await within(p).findByRole("button", { name: "Step 1: Make a project, done" })).toBeInTheDocument();
    expect(within(p).getByRole("heading", { name: "Add a resource" })).toBeInTheDocument();
    expect(within(p).queryByText(/✓ Done/)).not.toBeInTheDocument();
  });

  it("counts the user's own cards and decks", async () => {
    const user = userEvent.setup();
    const snap = demoSnapshot();
    snap.resources = [{ ...snap.resources[0], isDemo: false }];
    mockApi.getSetup.mockResolvedValue(snap);
    mockApi.listCards.mockResolvedValue([...demoCards(), ownCard(1), ownCard(2), ownCard(3)]);
    mockApi.listDecks.mockResolvedValue([ownDeck("a"), ownDeck("b")]);
    mockApi.currentProject.mockResolvedValue(projectView);
    mockApi.getConfig.mockResolvedValue(withGuide({ status: "active", step: 5 }));
    render(<App />);
    const p = await panel();
    expect(within(p).getByRole("heading", { name: "Make a few cards" })).toBeInTheDocument();
    expect(await within(p).findByText("3 of 5 cards")).toBeInTheDocument();
    expect(await within(p).findByRole("button", { name: "Step 2: Add a resource, done" })).toBeInTheDocument();

    await user.click(within(p).getByRole("button", { name: "Next" }));
    expect(await within(p).findByText("✓ Done (2 of 2 decks)")).toBeInTheDocument();

    await user.click(within(p).getByRole("button", { name: "Next" }));
    expect(within(p).getByRole("heading", { name: "Play both sides" })).toBeInTheDocument();
    await user.click(within(p).getByRole("button", { name: "Finish" }));
    expect(mockApi.updateSettings).toHaveBeenLastCalledWith({ guide: { status: "finished", step: 0 } });
  });

  it("can be restarted or resumed from Settings", async () => {
    const user = userEvent.setup();
    window.location.hash = "#/settings";
    mockApi.getConfig.mockResolvedValue(withGuide({ status: "skipped", step: 4 }));
    render(<App />);
    await screen.findByRole("heading", { name: "Settings" });
    expect(screen.getByText(/You closed it before the end/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Resume at step 5" }));
    const p = await panel();
    expect(within(p).getByRole("heading", { name: "Give your cards a look" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Close the guide" })).toBeInTheDocument();
  });
});
