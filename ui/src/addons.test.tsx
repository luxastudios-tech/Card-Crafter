import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { config, info, projectView } from "./test/fixtures";
import type { AddonLibrary, AddonReport, InstallPlan, InstallReport, InstalledAddon, RemovalReport, UpdatePlan, UpdateReport } from "./api/types";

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
  addonLibrary: vi.fn(),
  reveal: vi.fn(),
  planAddonUpdate: vi.fn(),
  previewAddonUpdate: vi.fn(),
  updateAddon: vi.fn(),
  addonRemovalPreview: vi.fn(),
  removeAddon: vi.fn(),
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
  chain: [],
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
  dependenciesInstalled: [],
});

beforeEach(() => {
  Object.values(mockApi).forEach((f) => f.mockReset());
  Object.values(mockDialogs).forEach((f) => f.mockReset());
  mockApi.getAppInfo.mockResolvedValue(info);
  mockApi.getConfig.mockResolvedValue(config);
  mockApi.currentProject.mockResolvedValue(projectView);
  mockApi.listProjects.mockResolvedValue([]);
  mockApi.installedAddons.mockResolvedValue([]);
  mockApi.addonLibrary.mockResolvedValue({ directory: "C:/Users/me/Documents/CardForge/Addons", entries: [] });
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

  it("replaces untouched demo content by default, without asking", async () => {
    const user = userEvent.setup();
    await openAddons();
    mockDialogs.pickAddon.mockResolvedValue("C:/addons/realms.cfaddon");
    mockApi.planAddonInstall.mockResolvedValue(
      plan({
        conflicts: [
          {
            itemKey: "element.fire",
            kind: "element",
            name: "Fire",
            message: "This project's demo content has a element named \"Fire\" that you haven't changed.",
            choices: ["replace", "rename", "useExisting"],
            default: "replace",
            demo: true,
          },
        ],
        rulesDemo: true,
      }),
    );
    await user.click(screen.getByRole("button", { name: "Install addon…" }));
    const dialog = await screen.findByRole("dialog", { name: "Install Five Realms" });
    await user.click(within(dialog).getByRole("button", { name: "Next" }));
    expect(within(dialog).getByText(/demo content you haven't changed/)).toBeInTheDocument();
    expect(within(dialog).getByRole("combobox", { name: "Choice for element Fire" })).toHaveValue("replace");
    expect(within(dialog).getByRole("radio", { name: "Use the addon's rules instead" })).toBeChecked();
    expect(within(dialog).getByRole("checkbox", { name: /sample cards/ })).toBeChecked();
    mockApi.previewAddonInstall.mockResolvedValue({ ...result(true), cardsReplaced: 26 });
    await user.click(within(dialog).getByRole("button", { name: "Preview" }));
    expect(within(dialog).getByRole("list", { name: "Install preview" })).toHaveTextContent("Demo cards replaced by the addon's version: 26");
    mockApi.installAddon.mockResolvedValue(result(false));
    await user.click(within(dialog).getByRole("button", { name: "Install" }));
    expect(screen.queryByRole("dialog", { name: "Replace project content?" })).not.toBeInTheDocument();
    expect(mockApi.installAddon).toHaveBeenCalledWith(
      "C:/addons/realms.cfaddon",
      expect.objectContaining({ includeCards: true, rules: "replace", names: { "element.fire": "replace" }, confirmed: false }),
    );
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

const realms: InstalledAddon = {
  id: "tester.five-realms",
  name: "Five Realms",
  version: "1.0.0",
  type: "game",
  author: "Tester",
  description: "",
  installedAt: "2026-12-07T10:00:00Z",
  items: 60,
  edited: 2,
};

const updatePlan = (over: Partial<UpdatePlan> = {}): UpdatePlan => ({
  report: report({ manifest: { ...report().manifest!, version: "1.1.0" } }),
  fromVersion: "1.0.0",
  toVersion: "1.1.0",
  downgrade: false,
  unchanged: 50,
  blockers: [],
  rows: [
    { key: "element.air", kind: "element", name: "Air", status: "updated", message: "Updated: you had not changed it.", choices: [] },
    {
      key: "element.earth",
      kind: "element",
      name: "Earth",
      status: "conflict",
      message: "Changed by you and in the new version.",
      choices: ["keepMine", "takeTheirs", "keepBoth"],
      default: "keepMine",
      mine: { name: "Earth", data: { description: "My earth.", color: "#00aa00" } },
      theirs: { name: "Earth", data: { description: "New earth.", color: "#00aa00" } },
    },
    { key: "element.gale", kind: "element", name: "Gale", status: "removed", message: "No longer in it.", choices: ["remove", "keep"], default: "remove" },
  ],
  ...over,
});

const updateResult = (preview: boolean): UpdateReport => ({
  addonId: "tester.five-realms",
  name: "Five Realms",
  fromVersion: "1.0.0",
  toVersion: "1.1.0",
  preview,
  updated: ['element "Air"'],
  kept: ['element "Earth" (your version)'],
  added: [],
  removed: ['element "Gale"'],
  detached: [],
  skipped: [],
  templatesPublished: ['"Unit frame" version 2'],
  effectsUpdated: [],
  effectsAdded: [],
  assetsAdded: 0,
  cardsUpdated: 0,
  cardsAdded: 0,
  rules: "The game rules are unchanged.",
  warnings: [],
});

describe("updating and removing addons", () => {
  it("compares, lets the person choose, previews, then updates", async () => {
    const user = userEvent.setup();
    mockApi.installedAddons.mockResolvedValue([realms]);
    await openAddons();
    mockDialogs.pickAddon.mockResolvedValue("C:/addons/realms-1.1.cfaddon");
    mockApi.planAddonUpdate.mockResolvedValue(updatePlan());
    await user.click(await screen.findByRole("button", { name: "Update Five Realms" }));
    const dialog = await screen.findByRole("dialog", { name: "Update Five Realms" });
    expect(within(dialog).getByText(/Version 1.0.0 is installed. This file has version 1.1.0/)).toBeInTheDocument();
    const table = within(dialog).getByRole("table", { name: "Update changes" });
    expect(within(table).getByText("Changed on both sides")).toBeInTheDocument();
    expect(within(table).getByRole("combobox", { name: "Choice for element Earth" })).toHaveValue("keepMine");

    // Side-by-side compare shows only the fields that differ.
    await user.click(within(table).getByRole("button", { name: "Compare" }));
    const compare = within(dialog).getByRole("table", { name: "Compare Earth" });
    expect(compare).toHaveTextContent("descriptionMy earth.New earth.");
    expect(compare).not.toHaveTextContent("color");

    mockApi.previewAddonUpdate.mockResolvedValue(updateResult(true));
    await user.click(within(dialog).getByRole("button", { name: "Preview" }));
    expect(mockApi.previewAddonUpdate).toHaveBeenCalledWith("C:/addons/realms-1.1.cfaddon", { choices: {}, confirmed: true });
    const summary = within(dialog).getByRole("list", { name: "Update preview" });
    expect(summary).toHaveTextContent('Removed: element "Gale"');
    expect(summary).toHaveTextContent("keep their current look until you apply it");
    expect(mockApi.updateAddon).not.toHaveBeenCalled();

    mockApi.updateAddon.mockResolvedValue(updateResult(false));
    await user.click(within(dialog).getByRole("button", { name: "Update" }));
    expect(mockApi.updateAddon).toHaveBeenCalledWith("C:/addons/realms-1.1.cfaddon", { choices: {}, confirmed: false });
    expect(await within(dialog).findByText("Five Realms is updated to 1.1.0.")).toBeInTheDocument();
  });

  it("asks before taking the new version over the person's changes", async () => {
    const user = userEvent.setup();
    mockApi.installedAddons.mockResolvedValue([realms]);
    await openAddons();
    mockDialogs.pickAddon.mockResolvedValue("C:/addons/realms-1.1.cfaddon");
    mockApi.planAddonUpdate.mockResolvedValue(updatePlan());
    await user.click(await screen.findByRole("button", { name: "Update Five Realms" }));
    const dialog = await screen.findByRole("dialog", { name: "Update Five Realms" });
    await user.selectOptions(within(dialog).getByRole("combobox", { name: "Choice for element Earth" }), "takeTheirs");
    mockApi.previewAddonUpdate.mockResolvedValue(updateResult(true));
    await user.click(within(dialog).getByRole("button", { name: "Preview" }));
    await user.click(within(dialog).getByRole("button", { name: "Update" }));
    expect(mockApi.updateAddon).not.toHaveBeenCalled();
    const confirm = screen.getByRole("dialog", { name: "Replace your changes?" });
    mockApi.updateAddon.mockResolvedValue(updateResult(false));
    await user.click(within(confirm).getByRole("button", { name: "Update anyway" }));
    expect(mockApi.updateAddon).toHaveBeenCalledWith("C:/addons/realms-1.1.cfaddon", {
      choices: { "element.earth": "takeTheirs" },
      confirmed: true,
    });
  });

  it("opens the update when the chosen file's addon is already installed", async () => {
    const user = userEvent.setup();
    mockApi.installedAddons.mockResolvedValue([realms]);
    await openAddons();
    await screen.findByRole("table", { name: "Installed addons" });
    mockDialogs.pickAddon.mockResolvedValue("C:/addons/realms-1.1.cfaddon");
    mockApi.planAddonInstall.mockResolvedValue(plan({ blockers: ["Five Realms is already installed in this project"] }));
    mockApi.planAddonUpdate.mockResolvedValue(updatePlan());
    await user.click(screen.getByRole("button", { name: "Install addon…" }));
    expect(await screen.findByRole("dialog", { name: "Update Five Realms" })).toBeInTheDocument();
    expect(screen.queryByRole("dialog", { name: "Install Five Realms" })).not.toBeInTheDocument();
  });

  it("refuses a file of a different addon for Update", async () => {
    const user = userEvent.setup();
    mockApi.installedAddons.mockResolvedValue([realms]);
    await openAddons();
    mockDialogs.pickAddon.mockResolvedValue("C:/addons/storm.cfaddon");
    mockApi.planAddonUpdate.mockResolvedValue(
      updatePlan({ report: report({ manifest: { ...report().manifest!, id: "tester.storm", name: "Storm pack" } }) }),
    );
    await user.click(await screen.findByRole("button", { name: "Update Five Realms" }));
    expect(await screen.findByText(/That file is Storm pack \(tester.storm\), not Five Realms/)).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("previews a removal, listing what is kept and why, before removing", async () => {
    const user = userEvent.setup();
    mockApi.installedAddons.mockResolvedValue([realms]);
    await openAddons();
    const removal = (preview: boolean): RemovalReport => ({
      addonId: "tester.five-realms",
      name: "Five Realms",
      preview,
      removed: ['element "Gale"'],
      kept: ['element "Water": you changed it', 'element "Fire": still used by card "My card"'],
      rulesRemoved: false,
      effectsRemoved: ["tester.echo"],
      assetsRemoved: 0,
    });
    mockApi.addonRemovalPreview.mockResolvedValue(removal(true));
    await user.click(await screen.findByRole("button", { name: "Remove Five Realms" }));
    const dialog = await screen.findByRole("dialog", { name: "Remove Five Realms" });
    const list = within(dialog).getByRole("list", { name: "Removal preview" });
    expect(list).toHaveTextContent('Will be kept: element "Water": you changed it, element "Fire": still used by card "My card"');
    expect(mockApi.removeAddon).not.toHaveBeenCalled();
    mockApi.removeAddon.mockResolvedValue(removal(false));
    await user.click(within(dialog).getByRole("button", { name: "Remove addon" }));
    expect(mockApi.removeAddon).toHaveBeenCalledWith("tester.five-realms", true);
    expect(await within(dialog).findByText("Five Realms is removed from this project.")).toBeInTheDocument();
  });

  it("sends the demo content to Game setup instead", async () => {
    mockApi.installedAddons.mockResolvedValue([{ ...realms, id: "cardforge.demo", name: "CardForge demo" }]);
    await openAddons();
    expect(await screen.findByRole("link", { name: "Update or remove it in Game setup" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Remove CardForge demo" })).not.toBeInTheDocument();
  });
});

const shelf = (): AddonLibrary => ({
  directory: "C:/Users/me/Documents/CardForge/Addons",
  entries: [
    { path: "C:/lib/realms-1.1.cfaddon", fileName: "realms-1.1.cfaddon", status: "valid", manifest: { ...report().manifest!, version: "1.1.0" }, problems: [] },
    {
      path: "C:/lib/storm.cfaddon",
      fileName: "storm.cfaddon",
      status: "valid",
      manifest: { ...report().manifest!, id: "tester.storm", name: "Storm pack", type: "pack", dependencies: [{ id: "tester.five-realms", version: "^1.0", optional: false }] },
      problems: [],
    },
    { path: "C:/lib/broken.cfaddon", fileName: "broken.cfaddon", status: "invalid", problems: ["this file is not a valid addon package (zip)"] },
  ],
});

describe("addon library", () => {
  it("lists library files with their status and installs one with its dependencies first", async () => {
    const user = userEvent.setup();
    mockApi.addonLibrary.mockResolvedValue(shelf());
    await openAddons();
    await user.click(screen.getByRole("tab", { name: /Library/ }));
    const table = await screen.findByRole("table", { name: "Addon library" });
    expect(within(table).getByText("Cannot be used")).toBeInTheDocument();
    expect(within(table).getByText("this file is not a valid addon package (zip)")).toBeInTheDocument();
    expect(within(table).getByText(/Needs: tester.five-realms \^1.0/)).toBeInTheDocument();

    mockApi.planAddonInstall.mockResolvedValue(
      plan({
        report: report({ manifest: { ...report().manifest!, id: "tester.storm", name: "Storm pack", type: "pack" } }),
        conflicts: [],
        rulesConflict: false,
        chain: [{ path: "C:/lib/realms-1.1.cfaddon", id: "tester.five-realms", name: "Five Realms", version: "1.1.0", neededBy: "Storm pack (^1.0)" }],
      }),
    );
    await user.click(within(table).getByRole("button", { name: "Install Storm pack 1.0.0" }));
    expect(mockApi.planAddonInstall).toHaveBeenCalledWith("C:/lib/storm.cfaddon");
    const dialog = await screen.findByRole("dialog", { name: "Install Storm pack" });
    expect(within(dialog).getByRole("list", { name: "Dependencies to install first" })).toHaveTextContent("Five Realms 1.1.0 (needed by Storm pack (^1.0))");
  });

  it("offers the newer library version of an installed addon", async () => {
    const user = userEvent.setup();
    mockApi.installedAddons.mockResolvedValue([realms]);
    mockApi.addonLibrary.mockResolvedValue(shelf());
    await openAddons();
    mockApi.planAddonUpdate.mockResolvedValue(updatePlan());
    await user.click(await screen.findByRole("button", { name: "Update Five Realms to 1.1.0" }));
    expect(mockApi.planAddonUpdate).toHaveBeenCalledWith("C:/lib/realms-1.1.cfaddon");
    expect(mockDialogs.pickAddon).not.toHaveBeenCalled();
    expect(await screen.findByRole("dialog", { name: "Update Five Realms" })).toBeInTheDocument();
  });
});

describe("new project from an addon", () => {
  it("can start from a game addon in the library", async () => {
    const user = userEvent.setup();
    mockApi.currentProject.mockResolvedValue(null);
    mockApi.addonLibrary.mockResolvedValue(shelf());
    window.location.hash = "#/projects";
    render(<App />);
    await user.click(await screen.findByRole("button", { name: "New project" }));
    const dialog = screen.getByRole("dialog", { name: "New project" });
    const pick = await within(dialog).findByRole("combobox", { name: "Game addon from the library" });
    expect(within(pick).queryByText(/Storm pack/)).not.toBeInTheDocument();
    mockApi.inspectAddon.mockResolvedValue(report({ manifest: { ...report().manifest!, version: "1.1.0" } }));
    await user.selectOptions(pick, "C:/lib/realms-1.1.cfaddon");
    expect(mockApi.inspectAddon).toHaveBeenCalledWith("C:/lib/realms-1.1.cfaddon");
    expect(await within(dialog).findByDisplayValue("Five Realms")).toBeInTheDocument();
    expect(mockDialogs.pickAddon).not.toHaveBeenCalled();
  });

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
