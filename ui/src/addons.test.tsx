import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { config, info, projectView } from "./test/fixtures";
import type { AddonReport, InstallPlan, InstallReport } from "./api/types";

const mockApi = vi.hoisted(() => ({
  getAppInfo: vi.fn(),
  getConfig: vi.fn(),
  currentProject: vi.fn(),
  listProjects: vi.fn(),
  createProject: vi.fn(),
  createProjectFromAddon: vi.fn(),
  inspectAddon: vi.fn(),
  planAddonInstall: vi.fn(),
  previewAddonInstall: vi.fn(),
  installAddon: vi.fn(),
  installedAddons: vi.fn(),
  effectLibrary: vi.fn(),
  listAssets: vi.fn(),
  listBackups: vi.fn(),
  logFrontendError: vi.fn(),
}));

vi.mock("./api/client", async (orig) => {
  const actual = await orig<typeof import("./api/client")>();
  return { ...actual, api: mockApi };
});
const mockDialogs = vi.hoisted(() => ({ pickAddon: vi.fn(), pickFolder: vi.fn(), pickFiles: vi.fn(), pickProjectArchive: vi.fn() }));
vi.mock("./api/dialogs", () => ({ dialogs: mockDialogs }));

import { App } from "./App";

const report = (over: Partial<AddonReport> = {}): AddonReport => ({
  path: "C:/addons/realms.cfaddon",
  status: "valid",
  manifest: {
    manifestVersion: 1,
    id: "tester.five-realms",
    name: "Five Realms",
    version: "1.0.0",
    type: "game",
    author: "Tester",
    description: "A test game.",
    license: "CC-BY-4.0",
    tags: [],
    compatibility: { minAppVersion: "0.1.0", contentFormat: 1 },
    dependencies: [],
    conflicts: [],
    contents: {},
  },
  errors: [],
  incompatible: [],
  warnings: [],
  counts: { elements: 5, templates: 2, cards: 26 },
  hasRules: true,
  effects: [],
  scripts: "",
  ...over,
});

const plan = (over: Partial<InstallPlan> = {}): InstallPlan => ({
  report: report(),
  conflicts: [
    { itemKey: "element.fire", kind: "element", name: "Fire", message: "This project already has an element called \"Fire\".", choices: ["rename", "useExisting", "replace"], default: "rename" },
  ],
  rulesConflict: true,
  blockers: [],
  ...over,
});

const result = (preview: boolean): InstallReport => ({
  addonId: "tester.five-realms",
  name: "Five Realms",
  version: "1.0.0",
  preview,
  added: ["element Water"],
  replaced: [],
  usedExisting: ["element Fire"],
  renamed: [],
  assetsAdded: 3,
  assetsReused: 0,
  effectsAdded: [],
  effectsKept: [],
  cardsAdded: 0,
  cardsSkipped: [],
  rules: "This project's game rules were kept.",
  warnings: [],
});

beforeEach(() => {
  Object.values(mockApi).forEach((f) => f.mockReset());
  Object.values(mockDialogs).forEach((f) => f.mockReset());
  mockApi.getAppInfo.mockResolvedValue(info);
  mockApi.getConfig.mockResolvedValue(config);
  mockApi.currentProject.mockResolvedValue(projectView);
  mockApi.listProjects.mockResolvedValue([]);
  mockApi.installedAddons.mockResolvedValue([]);
  mockApi.effectLibrary.mockResolvedValue([]);
  mockApi.listAssets.mockResolvedValue([]);
  mockApi.listBackups.mockResolvedValue([]);
  mockApi.logFrontendError.mockResolvedValue(undefined);
});

async function openAddons() {
  window.location.hash = "#/addons";
  render(<App />);
  await screen.findByRole("heading", { name: "Addons", level: 1 });
}

describe("addons screen", () => {
  it("lists the addons installed in the project", async () => {
    mockApi.installedAddons.mockResolvedValue([
      { id: "cardforge.demo", name: "CardForge demo", version: "0.1.0", type: "game", author: "CardForge", description: "", installedAt: "2026-12-07T10:00:00Z", items: 63, edited: 2 },
    ]);
    await openAddons();
    const table = await screen.findByRole("table", { name: "Installed addons" });
    expect(within(table).getByText("CardForge demo")).toBeInTheDocument();
    expect(within(table).getByText(/2 changed by you/)).toBeInTheDocument();
  });

  it("walks through details, choices and preview before installing", async () => {
    const user = userEvent.setup();
    await openAddons();
    mockDialogs.pickAddon.mockResolvedValue("C:/addons/realms.cfaddon");
    mockApi.planAddonInstall.mockResolvedValue(plan());
    await user.click(screen.getByRole("button", { name: "Install addon…" }));
    const dialog = await screen.findByRole("dialog", { name: "Install Five Realms" });
    expect(within(dialog).getByRole("table", { name: "Addon contents" })).toHaveTextContent("Sample cards26");

    await user.click(within(dialog).getByRole("button", { name: "Next" }));
    await user.selectOptions(within(dialog).getByRole("combobox", { name: "Choice for element Fire" }), "useExisting");
    expect(within(dialog).getByRole("radio", { name: "Keep this project's rules" })).toBeChecked();
    expect(within(dialog).getByRole("checkbox", { name: /sample cards/ })).not.toBeChecked();

    mockApi.previewAddonInstall.mockResolvedValue(result(true));
    await user.click(within(dialog).getByRole("button", { name: "Preview" }));
    expect(mockApi.previewAddonInstall).toHaveBeenCalledWith("C:/addons/realms.cfaddon", {
      includeCards: false,
      rules: "keep",
      names: { "element.fire": "useExisting" },
      confirmed: true,
    });
    expect(within(dialog).getByRole("list", { name: "Install preview" })).toHaveTextContent("Uses your existing: element Fire");
    expect(mockApi.installAddon).not.toHaveBeenCalled();

    mockApi.installAddon.mockResolvedValue(result(false));
    await user.click(within(dialog).getByRole("button", { name: "Install" }));
    expect(mockApi.installAddon).toHaveBeenCalledWith("C:/addons/realms.cfaddon", expect.objectContaining({ confirmed: false }));
    expect(await within(dialog).findByText("Five Realms 1.0.0 is installed.")).toBeInTheDocument();
    expect(mockApi.installedAddons).toHaveBeenCalledTimes(2);
  });

  it("asks before an install that replaces project content", async () => {
    const user = userEvent.setup();
    await openAddons();
    mockDialogs.pickAddon.mockResolvedValue("C:/addons/realms.cfaddon");
    mockApi.planAddonInstall.mockResolvedValue(plan());
    await user.click(screen.getByRole("button", { name: "Install addon…" }));
    const dialog = await screen.findByRole("dialog", { name: "Install Five Realms" });
    await user.click(within(dialog).getByRole("button", { name: "Next" }));
    await user.click(within(dialog).getByRole("radio", { name: "Use the addon's rules instead" }));
    mockApi.previewAddonInstall.mockResolvedValue(result(true));
    await user.click(within(dialog).getByRole("button", { name: "Preview" }));
    await user.click(within(dialog).getByRole("button", { name: "Install" }));
    expect(mockApi.installAddon).not.toHaveBeenCalled();
    const confirm = screen.getByRole("dialog", { name: "Replace project content?" });
    mockApi.installAddon.mockResolvedValue(result(false));
    await user.click(within(confirm).getByRole("button", { name: "Replace and install" }));
    expect(mockApi.installAddon).toHaveBeenCalledWith("C:/addons/realms.cfaddon", expect.objectContaining({ rules: "replace", confirmed: true }));
  });

  it("shows why an addon cannot be installed and offers no way on", async () => {
    const user = userEvent.setup();
    await openAddons();
    mockDialogs.pickAddon.mockResolvedValue("C:/addons/storm.cfaddon");
    mockApi.planAddonInstall.mockResolvedValue(plan({ blockers: ["this addon needs Five Realms 1.x, which is not installed"] }));
    await user.click(screen.getByRole("button", { name: "Install addon…" }));
    const dialog = await screen.findByRole("dialog", { name: "Install Five Realms" });
    expect(within(dialog).getByText(/needs Five Realms 1.x/)).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Next" })).toBeDisabled();
  });
});

describe("new project from an addon", () => {
  it("creates the project with the addon installed", async () => {
    const user = userEvent.setup();
    mockApi.currentProject.mockResolvedValue(null);
    window.location.hash = "#/projects";
    render(<App />);
    await user.click(await screen.findByRole("button", { name: "New project" }));
    const dialog = screen.getByRole("dialog", { name: "New project" });
    mockDialogs.pickAddon.mockResolvedValue("C:/addons/realms.cfaddon");
    mockApi.inspectAddon.mockResolvedValue(report());
    await user.click(within(dialog).getByRole("button", { name: "Start from an addon…" }));
    expect(await within(dialog).findByDisplayValue("Five Realms")).toBeInTheDocument();
    mockApi.createProjectFromAddon.mockResolvedValue({ project: projectView, install: result(false) });
    mockApi.currentProject.mockResolvedValue(projectView);
    await user.click(within(dialog).getByRole("button", { name: "Create project" }));
    expect(mockApi.createProjectFromAddon).toHaveBeenCalledWith("Five Realms", "", "C:/addons/realms.cfaddon", {
      includeCards: true,
      rules: "keep",
      names: {},
      confirmed: false,
    });
    expect(mockApi.createProject).not.toHaveBeenCalled();
  });

  it("refuses a content pack as a starting point", async () => {
    const user = userEvent.setup();
    mockApi.currentProject.mockResolvedValue(null);
    window.location.hash = "#/projects";
    render(<App />);
    await user.click(await screen.findByRole("button", { name: "New project" }));
    const dialog = screen.getByRole("dialog", { name: "New project" });
    mockDialogs.pickAddon.mockResolvedValue("C:/addons/storm.cfaddon");
    const pack = report();
    pack.manifest = { ...pack.manifest!, type: "pack", name: "Storm pack" };
    mockApi.inspectAddon.mockResolvedValue(pack);
    await user.click(within(dialog).getByRole("button", { name: "Start from an addon…" }));
    expect(await within(dialog).findByText(/This is a content pack/)).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Create project" })).toBeDisabled();
  });
});
