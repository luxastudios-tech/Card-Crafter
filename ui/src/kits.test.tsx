import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router-dom";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { config, projectView } from "./test/fixtures";

const mockApi = vi.hoisted(() => ({ listProjects: vi.fn(), createProject: vi.fn(), addonLibrary: vi.fn() }));
const mockReady = vi.hoisted(() => vi.fn());
const mockKits = vi.hoisted(() => ({ list: vi.fn(), create: vi.fn() }));
const app = vi.hoisted(() => ({ setProject: vi.fn(), refresh: vi.fn() }));
vi.mock("./api/client", async (orig) => ({ ...(await orig<typeof import("./api/client")>()), api: mockApi }));
vi.mock("./projects/kits", () => ({ kitsApi: mockKits }));
vi.mock("./ready/api", async (orig) => ({ ...(await orig<typeof import("./ready/api")>()), readyApi: { create: mockReady } }));
vi.mock("./state/AppContext", () => ({ useApp: () => ({ config, project: null, ...app }) }));

import { Projects } from "./routes/Projects";

const duel = {
  id: "duel",
  name: "Duel",
  summary: "Two players fight.",
  howToPlay: ["Bring the other player to 0.", "Mana grows."],
  changeFirst: "Change the cards first.",
  cards: 22,
  decks: 2,
  opponents: 1,
  wholeGame: true,
};

async function open() {
  const user = userEvent.setup();
  render(
    <MemoryRouter initialEntries={["/projects?new=1"]}>
      <Projects />
    </MemoryRouter>,
  );
  const dialog = within(await screen.findByRole("dialog", { name: "New project" }));
  await user.type(dialog.getByLabelText("Name"), "Mine");
  return { user, dialog };
}

beforeEach(() => {
  [mockApi, mockKits, app].forEach((m) => Object.values(m).forEach((f) => f.mockReset()));
  mockReady.mockReset();
  localStorage.clear();
  mockApi.listProjects.mockResolvedValue([]);
  mockApi.addonLibrary.mockResolvedValue({ entries: [] });
  mockKits.list.mockResolvedValue([duel]);
});

describe("starter kits", () => {
  it("explains a kit and starts a project from it", async () => {
    mockKits.create.mockResolvedValue(projectView);
    const { user, dialog } = await open();
    const pick = await dialog.findByLabelText("Start from a small working game");
    expect(dialog.getByLabelText(/Include demo content/)).toBeInTheDocument();
    await user.selectOptions(pick, "Duel");
    expect(dialog.getByText("Two players fight.")).toBeInTheDocument();
    expect(dialog.getByText("Mana grows.")).toBeInTheDocument();
    expect(dialog.getByText(/22 cards, 2 ready decks and 1 computer opponent\./)).toBeInTheDocument();
    // A kit is a whole game, so the demo is not offered beside it.
    expect(dialog.queryByLabelText(/Include demo content/)).toBeNull();
    await user.click(dialog.getByLabelText(/Set up a whole game/));
    await user.click(dialog.getByRole("button", { name: "Create project" }));
    expect(mockKits.create).toHaveBeenCalledWith("Mine", "", "duel", false);
    expect(app.setProject).toHaveBeenCalledWith(projectView);
    expect(mockApi.createProject).not.toHaveBeenCalled();
  });

  it("offers a whole game only around kits it suits", async () => {
    mockKits.list.mockResolvedValue([duel, { ...duel, id: "coop", name: "Cooperative", wholeGame: false }]);
    const { user, dialog } = await open();
    const pick = await dialog.findByLabelText("Start from a small working game");
    await user.selectOptions(pick, "Duel");
    expect(dialog.getByLabelText(/Set up a whole game/)).toBeChecked();
    await user.selectOptions(pick, "Cooperative");
    expect(dialog.queryByLabelText(/Set up a whole game/)).toBeNull();
  });

  it("starts as before without a kit, also when the kits cannot be read", async () => {
    mockKits.list.mockRejectedValue(new Error("no"));
    mockApi.createProject.mockResolvedValue(projectView);
    const { user, dialog } = await open();
    expect(dialog.queryByLabelText("Start from a small working game")).toBeNull();
    await user.click(dialog.getByLabelText(/Set up a whole game/));
    await user.click(dialog.getByRole("button", { name: "Create project" }));
    expect(mockApi.createProject).toHaveBeenCalledWith("Mine", "", true);
    expect(mockKits.create).not.toHaveBeenCalled();
  });
});
