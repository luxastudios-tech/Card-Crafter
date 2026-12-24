import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { config, info, projectView } from "./test/fixtures";

const mockApi = vi.hoisted(() => ({
  getAppInfo: vi.fn(),
  getConfig: vi.fn(),
  currentProject: vi.fn(),
  listProjects: vi.fn(),
  createProject: vi.fn(),
  openProject: vi.fn(),
  closeProject: vi.fn(),
  updateSettings: vi.fn(),
  removeRecent: vi.fn(),
  discoverEffects: vi.fn(),
  listAssets: vi.fn(),
  listBackups: vi.fn(),
  logFrontendError: vi.fn(),
}));

vi.mock("./api/client", async (orig) => {
  const actual = await orig<typeof import("./api/client")>();
  return { ...actual, api: mockApi };
});
vi.mock("./api/dialogs", () => ({ dialogs: { pickFolder: vi.fn(), pickFiles: vi.fn(), pickProjectArchive: vi.fn(), saveProjectArchive: vi.fn() } }));

import { App } from "./App";

beforeEach(() => {
  window.location.hash = "#/";
  Object.values(mockApi).forEach((f) => f.mockReset());
  mockApi.getAppInfo.mockResolvedValue(info);
  mockApi.getConfig.mockResolvedValue(config);
  mockApi.currentProject.mockResolvedValue(null);
  mockApi.listProjects.mockResolvedValue([]);
  mockApi.discoverEffects.mockResolvedValue({ effects: [], conflicts: [] });
  mockApi.listAssets.mockResolvedValue([]);
  mockApi.listBackups.mockResolvedValue([]);
  mockApi.logFrontendError.mockResolvedValue(undefined);
});

describe("application shell", () => {
  it("starts on Home and lists recent projects", async () => {
    render(<App />);
    expect(await screen.findByRole("heading", { name: "Welcome to Homebrew" })).toBeInTheDocument();
    const recent = screen.getByRole("list", { name: "Recent projects" });
    expect(within(recent).getByText("Alpha")).toBeInTheDocument();
  });

  it("navigates between Home, Projects and Settings", async () => {
    const user = userEvent.setup();
    render(<App />);
    await screen.findByRole("heading", { name: "Welcome to Homebrew" });
    const nav = screen.getByRole("navigation", { name: "Main" });
    await user.click(within(nav).getByRole("link", { name: "Projects" }));
    expect(await screen.findByRole("heading", { name: "Projects" })).toBeInTheDocument();
    expect(screen.getByText(/No projects yet/)).toBeInTheDocument();
    await user.click(within(nav).getByRole("link", { name: "Settings" }));
    expect(await screen.findByRole("heading", { name: "Settings" })).toBeInTheDocument();
    await user.click(within(nav).getByRole("link", { name: "Home" }));
    expect(await screen.findByRole("heading", { name: "Welcome to Homebrew" })).toBeInTheDocument();
  });

  it("shows no disabled placeholder sections", async () => {
    render(<App />);
    await screen.findByRole("heading", { name: "Welcome to Homebrew" });
    const nav = screen.getByRole("navigation", { name: "Main" });
    expect(nav.querySelectorAll('[aria-disabled="true"]')).toHaveLength(0);
  });

  it("groups the sidebar into sections once a project is open", async () => {
    mockApi.currentProject.mockResolvedValue(projectView);
    render(<App />);
    await screen.findByRole("heading", { name: "Welcome to Homebrew" });
    const nav = screen.getByRole("navigation", { name: "Main" });
    const design = within(nav).getByRole("list", { name: "Design" });
    expect(within(design).getByRole("link", { name: "Cards" })).toBeInTheDocument();
    const play = within(nav).getByRole("list", { name: "Play and test" });
    expect(within(play).getByRole("link", { name: "Test bench" })).toBeInTheDocument();
    const share = within(nav).getByRole("list", { name: "Share" });
    expect(within(share).getByRole("link", { name: "Publish" })).toBeInTheDocument();
    expect(within(nav).getByRole("link", { name: /Alpha, switch project/ })).toHaveAttribute("href", "#/projects");
  });

  it("switches the color theme from the sidebar", async () => {
    const user = userEvent.setup();
    mockApi.updateSettings.mockResolvedValue({ ...config, ui: { ...config.ui, theme: "homebrew" } });
    render(<App />);
    await screen.findByRole("heading", { name: "Welcome to Homebrew" });
    const sw = screen.getByRole("group", { name: "Color theme" });
    await user.click(within(sw).getByRole("button", { name: "Homebrew" }));
    expect(mockApi.updateSettings).toHaveBeenCalledWith({ theme: "homebrew" });
    await waitFor(() => expect(document.documentElement.dataset.theme).toBe("homebrew"));
    expect(within(sw).getByRole("button", { name: "Homebrew" })).toHaveAttribute("aria-pressed", "true");
  });

  it("hides the project section until a project is open", async () => {
    render(<App />);
    await screen.findByRole("heading", { name: "Welcome to Homebrew" });
    expect(screen.queryByRole("link", { name: "Current project" })).toBeNull();
  });

  it("shows a clear error when the core is unreachable", async () => {
    mockApi.getAppInfo.mockRejectedValue({ code: "io", message: "boom" });
    render(<App />);
    expect(await screen.findByRole("alert")).toHaveTextContent("boom");
  });

  it("shows settings repair notices from startup", async () => {
    mockApi.getAppInfo.mockResolvedValue({ ...info, startupNotices: [{ kind: "field_reset", message: 'Setting "ui" was invalid' }] });
    render(<App />);
    expect(await screen.findByText(/Settings were repaired/)).toBeInTheDocument();
    expect(screen.getByText(/Setting "ui" was invalid/)).toBeInTheDocument();
  });
});

describe("projects", () => {
  it("creates a project and opens its workspace", async () => {
    const user = userEvent.setup();
    mockApi.createProject.mockResolvedValue(projectView);
    window.location.hash = "#/projects";
    render(<App />);
    await user.click(await screen.findByRole("button", { name: "New project" }));
    const dialog = screen.getByRole("dialog", { name: "New project" });
    await user.click(within(dialog).getByRole("button", { name: "Create project" }));
    expect(within(dialog).getByText("Give your project a name.")).toBeInTheDocument();
    expect(mockApi.createProject).not.toHaveBeenCalled();
    await user.type(within(dialog).getByLabelText("Name"), "Alpha");
    await user.click(within(dialog).getByLabelText(/Set up a whole game/));
    mockApi.currentProject.mockResolvedValue(projectView);
    await user.click(within(dialog).getByRole("button", { name: "Create project" }));
    expect(mockApi.createProject).toHaveBeenCalledWith("Alpha", "", true);
    expect(await screen.findByRole("heading", { name: "Alpha" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Current project" })).toBeInTheDocument();
  });

  it("reports unreadable project folders instead of hiding them", async () => {
    mockApi.listProjects.mockResolvedValue([{ path: "C:/P/Broken", summary: null, error: "project.json: invalid" }]);
    window.location.hash = "#/projects";
    render(<App />);
    expect(await screen.findByText(/Cannot be read: project.json: invalid/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Open" })).toBeDisabled();
  });
});

describe("settings", () => {
  it("persists the theme through the core", async () => {
    const user = userEvent.setup();
    mockApi.updateSettings.mockResolvedValue({ ...config, ui: { ...config.ui, theme: "dark" } });
    window.location.hash = "#/settings";
    render(<App />);
    await user.selectOptions(await screen.findByLabelText("Theme"), "dark");
    expect(mockApi.updateSettings).toHaveBeenCalledWith({ theme: "dark" });
    expect(await screen.findByText("Settings saved.")).toBeInTheDocument();
    expect(document.documentElement.dataset.theme).toBe("dark");
  });

  it("offers the Homebrew theme and applies it", async () => {
    const user = userEvent.setup();
    mockApi.updateSettings.mockResolvedValue({ ...config, ui: { ...config.ui, theme: "homebrew" } });
    window.location.hash = "#/settings";
    render(<App />);
    await user.selectOptions(await screen.findByLabelText("Theme"), "homebrew");
    expect(mockApi.updateSettings).toHaveBeenCalledWith({ theme: "homebrew" });
    expect(await screen.findByText("Settings saved.")).toBeInTheDocument();
    expect(document.documentElement.dataset.theme).toBe("homebrew");
  });

  it("lists discovered effects with their status and errors", async () => {
    mockApi.discoverEffects.mockResolvedValue({
      effects: [
        { source: "official", folder: "/b/debug-log", id: "cardforge.debug-log", name: "Debug Log", version: "1.0.0", status: "valid", errors: [], active: true },
        { source: "custom", folder: "/c/broken", id: "me.broken", name: "Broken", version: "1.0.0", status: "invalid", errors: ["syntax error: x"], active: false },
      ],
      conflicts: [],
    });
    window.location.hash = "#/settings";
    render(<App />);
    expect(await screen.findByText("Debug Log")).toBeInTheDocument();
    expect(screen.getByText("syntax error: x")).toBeInTheDocument();
    expect(screen.getByText("1 valid · 0 incompatible · 1 invalid")).toBeInTheDocument();
  });
});
