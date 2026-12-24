import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router-dom";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { config, info, projectView } from "./test/fixtures";

const ready = vi.hoisted(() => ({ status: vi.fn(), add: vi.fn(), dismiss: vi.fn(), fill: vi.fn(), create: vi.fn(), firstGame: vi.fn() }));
const mockApi = vi.hoisted(() => ({ listProjects: vi.fn(), createProject: vi.fn(), addonLibrary: vi.fn() }));
const app = vi.hoisted(() => ({ value: {} as Record<string, unknown> }));
vi.mock("./ready/api", async (orig) => ({ ...(await orig<typeof import("./ready/api")>()), readyApi: ready }));
vi.mock("./api/client", async (orig) => ({ ...(await orig<typeof import("./api/client")>()), api: mockApi }));
vi.mock("./projects/kits", () => ({ kitsApi: { list: () => Promise.resolve([]) } }));
vi.mock("./state/AppContext", () => ({ useApp: () => app.value }));

import type { ReadyStatus } from "./ready/api";
import { FirstGame } from "./ready/FirstGame";
import { ReadyPanel } from "./ready/ReadyPanel";
import { Projects } from "./routes/Projects";

const refresh = vi.fn();
const setProject = vi.fn();
const status = (more: Partial<ReadyStatus>): ReadyStatus => ({ missing: [], offer: false, spots: [], packsOff: false, cards: 10, decks: 2, ...more });

function panel(s: ReadyStatus) {
  ready.status.mockResolvedValue(s);
  render(<MemoryRouter><ReadyPanel /></MemoryRouter>);
  return userEvent.setup();
}

beforeEach(() => {
  [...Object.values(ready), ...Object.values(mockApi), refresh, setProject].forEach((f) => f.mockReset());
  localStorage.clear();
  mockApi.listProjects.mockResolvedValue([]);
  mockApi.addonLibrary.mockResolvedValue({ entries: [] });
  app.value = { info, config, project: projectView, refresh, setProject };
});

describe("ready-made parts", () => {
  it("offers an older game what it lacks, and adds what is ticked", async () => {
    const user = panel(status({ missing: ["shop", "modes", "events"], offer: true }));
    expect(await screen.findByText("New: ready-made parts for your game")).toBeInTheDocument();
    await user.click(screen.getByLabelText("Events and gifts"));
    ready.add.mockResolvedValue({ parts: ["shop", "modes"], noButton: ["shop", "modes"] });
    ready.status.mockResolvedValue(status({ missing: ["events"] }));
    await user.click(screen.getByRole("button", { name: "Add 2 of 3" }));
    expect(ready.add).toHaveBeenCalledWith(["shop", "modes"]);
    expect(await screen.findByText(/no button for them yet \(Shop, Runs and tournaments\)/)).toBeInTheDocument();
    // Asked once: the rest stays available without the offer.
    expect(await screen.findByText("Ready-made parts")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "No thanks" })).toBeNull();
  });

  it("takes no for an answer", async () => {
    const user = panel(status({ missing: ["packs"], offer: true }));
    ready.dismiss.mockResolvedValue(undefined);
    await user.click(await screen.findByRole("button", { name: "No thanks" }));
    expect(ready.dismiss).toHaveBeenCalled();
    expect(ready.add).not.toHaveBeenCalled();
  });

  it("does not add a shop while card packs are off", async () => {
    panel(status({ missing: ["shop"], packsOff: true }));
    expect(await screen.findByLabelText("Shop")).toBeDisabled();
    expect(screen.getByText(/Turn on card packs first/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /^Add/ })).toBeDisabled();
  });

  it("lists places that lost their deck and fills them", async () => {
    const spots = Array.from({ length: 8 }, (_, i) => ({ part: "campaign" as const, place: `stop ${i}`, needs: "deck" as const }));
    const user = panel(status({ spots }));
    expect(await screen.findByRole("link", { name: "stop 0" })).toHaveAttribute("href", "/campaigns");
    expect(screen.getByText("and 2 more")).toBeInTheDocument();
    ready.fill.mockResolvedValue([]);
    ready.status.mockResolvedValue(status({}));
    await user.click(screen.getByRole("button", { name: "Fill with my decks and cards" }));
    expect(await screen.findByText("Every place has a deck or card again.")).toBeInTheDocument();
    expect(screen.queryByText("Places waiting for a deck or card")).toBeNull();
  });

  it("asks for a deck first when there is none", async () => {
    panel(status({ decks: 0, spots: [{ part: "modes", place: "run", needs: "deck" }] }));
    expect(await screen.findByText(/Make a deck first/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Fill with my decks and cards" })).toBeDisabled();
  });
});

describe("the demo game", () => {
  it("is made on the first launch only", async () => {
    app.value = { ...app.value, config: { ...config, recentProjects: [] }, info: { ...info, startupNotices: [{ kind: "created_defaults", message: "" }] } };
    ready.firstGame.mockResolvedValue(true);
    const { unmount } = render(<FirstGame />);
    expect(screen.getByText(/Setting up a demo game/)).toBeInTheDocument();
    await waitFor(() => expect(refresh).toHaveBeenCalledTimes(1));
    expect(screen.queryByText(/Setting up a demo game/)).toBeNull();
    unmount();
    app.value = { ...app.value, info };
    render(<FirstGame />);
    expect(ready.firstGame).toHaveBeenCalledTimes(1);
  });

  it("is the default for a new project, and the last choice is remembered", async () => {
    ready.create.mockResolvedValue(projectView);
    mockApi.createProject.mockResolvedValue(projectView);
    const make = async (plain: boolean) => {
      const user = userEvent.setup();
      const view = render(<MemoryRouter initialEntries={["/projects?new=1"]}><Projects /></MemoryRouter>);
      const dialog = within(await screen.findByRole("dialog", { name: "New project" }));
      await user.type(dialog.getByLabelText("Name"), "Mine");
      if (plain) await user.click(dialog.getByLabelText(/Set up a whole game/));
      await user.click(dialog.getByRole("button", { name: "Create project" }));
      await waitFor(() => expect(setProject).toHaveBeenCalled());
      setProject.mockReset();
      view.unmount();
    };
    await make(false);
    expect(ready.create).toHaveBeenCalledWith("Mine", "");
    await make(true);
    await make(false);
    expect(ready.create).toHaveBeenCalledTimes(1);
    expect(mockApi.createProject).toHaveBeenCalledTimes(2);
  });
});
