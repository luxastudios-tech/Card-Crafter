import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { config, info, projectView } from "./test/fixtures";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";
import type { ExportDefaults, ExportPlan, ExportRequest } from "./api/types";

const mockApi = vi.hoisted(() => ({
  getAppInfo: vi.fn(),
  getConfig: vi.fn(),
  currentProject: vi.fn(),
  getSetup: vi.fn(),
  listCards: vi.fn(),
  addonExportDefaults: vi.fn(),
  planAddonExport: vi.fn(),
  exportAddon: vi.fn(),
  installedAddons: vi.fn(),
  effectLibrary: vi.fn(),
  listAssets: vi.fn(),
  logFrontendError: vi.fn(),
}));

vi.mock("./api/client", async (orig) => {
  const actual = await orig<typeof import("./api/client")>();
  return { ...actual, api: mockApi };
});
const mockDialogs = vi.hoisted(() => ({ saveAddon: vi.fn(), pickAddon: vi.fn() }));
vi.mock("./api/dialogs", () => ({ dialogs: mockDialogs }));

import { App } from "./App";

const snapshot = demoSnapshot();
const unit = snapshot.cardTypes.find((t) => t.name === "Unit")!;
const template = snapshot.templates[0];

const request = (): ExportRequest => ({
  details: { id: "me.demo-game", name: "Demo game", version: "1.0.0", type: "game", author: "", description: "", license: "", tags: [] },
  items: [{ kind: "cardType", id: unit.id }],
  includeRules: true,
  cards: [],
  copyDependencies: false,
});

const defaults = (over: Partial<ExportDefaults> = {}): ExportDefaults => ({
  request: request(),
  exportedBefore: false,
  previousVersion: null,
  lastExportedAt: null,
  ...over,
});

const plan = (over: Partial<ExportPlan> = {}): ExportPlan => ({
  items: [
    { kind: "cardType", id: unit.id, name: "Unit", key: "cardtype.unit", chosen: true, neededBy: [] },
    { kind: "template", id: template.id, name: template.name, key: "template.frame", chosen: false, neededBy: ['card type "Unit" (default template)'] },
  ],
  cards: [],
  assets: [],
  effects: [],
  dependencies: [],
  rules: true,
  requiresZones: [],
  requiresPhases: [],
  previousVersion: null,
  suggestedVersion: "1.0.0",
  errors: [],
  warnings: [],
  ...over,
});

beforeEach(() => {
  Object.values(mockApi).forEach((f) => f.mockReset());
  Object.values(mockDialogs).forEach((f) => f.mockReset());
  mockApi.getAppInfo.mockResolvedValue(info);
  mockApi.getConfig.mockResolvedValue(config);
  mockApi.currentProject.mockResolvedValue(projectView);
  mockApi.getSetup.mockResolvedValue(demoSnapshot());
  mockApi.listCards.mockResolvedValue(demoCards());
  mockApi.addonExportDefaults.mockResolvedValue(defaults());
  mockApi.planAddonExport.mockResolvedValue(plan());
  mockApi.installedAddons.mockResolvedValue([]);
  mockApi.effectLibrary.mockResolvedValue([]);
  mockApi.listAssets.mockResolvedValue([]);
  mockApi.logFrontendError.mockResolvedValue(undefined);
});

async function openExport() {
  window.location.hash = "#/addons/export";
  render(<App />);
  await screen.findByRole("heading", { name: "Export as addon", level: 1 });
  await screen.findByLabelText("Export check");
}

describe("export as addon", () => {
  it("is reached from the Addons screen", async () => {
    const user = userEvent.setup();
    window.location.hash = "#/addons";
    render(<App />);
    await user.click(await screen.findByRole("link", { name: "Export as addon…" }));
    expect(await screen.findByRole("heading", { name: "Export as addon", level: 1 })).toBeInTheDocument();
  });

  it("shows what is added automatically and why", async () => {
    await openExport();
    expect(screen.getByRole("checkbox", { name: "Unit" })).toBeChecked();
    const templateBox = screen.getByRole("checkbox", { name: new RegExp(template.name) });
    expect(templateBox).not.toBeChecked();
    expect(templateBox.closest("label")).toHaveTextContent('added: needed by card type "Unit" (default template)');
    expect(screen.getByLabelText("Export check")).toHaveTextContent("2 items, 0 sample cards");
  });

  it("asks the core again when the choices change", async () => {
    const user = userEvent.setup();
    await openExport();
    const fire = snapshot.elements.find((e) => e.name === "Fire")!;
    mockApi.planAddonExport.mockClear();
    await user.click(screen.getByRole("checkbox", { name: "Fire" }));
    await vi.waitFor(() => expect(mockApi.planAddonExport).toHaveBeenCalled());
    const last = mockApi.planAddonExport.mock.calls.at(-1)![0] as ExportRequest;
    expect(last.items).toContainEqual({ kind: "element", id: fire.id });
  });

  it("blocks the export while the check reports a problem", async () => {
    mockApi.planAddonExport.mockResolvedValue(plan({ errors: ['effect "other.zap" belongs to "other", but effects packed in this addon must use its own namespace "me"'] }));
    await openExport();
    expect(await screen.findByText(/must use its own namespace/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Export to the project's exports folder" })).toBeDisabled();
  });

  it("exports and then shows the next version", async () => {
    const user = userEvent.setup();
    await openExport();
    mockApi.exportAddon.mockResolvedValue({
      path: "C:/Projects/Demo/exports/demo-game-1.0.0.cfaddon",
      plan: plan(),
      report: { path: "x", status: "valid", manifest: { name: "Demo game", version: "1.0.0" }, errors: [], incompatible: [], warnings: [], counts: {}, hasRules: true, effects: [], scripts: "" },
    });
    const next = request();
    next.details.version = "1.0.1";
    mockApi.addonExportDefaults.mockResolvedValue(defaults({ request: next, exportedBefore: true, previousVersion: "1.0.0", lastExportedAt: "2026-12-07T18:00:00Z" }));
    await user.click(screen.getByRole("button", { name: "Export to the project's exports folder" }));
    expect(mockApi.exportAddon).toHaveBeenCalledWith(request(), null);
    expect(await screen.findByText(/Exported Demo game 1.0.0 to/)).toBeInTheDocument();
    expect(screen.getByLabelText(/^Version/)).toHaveValue("1.0.1");
    expect(screen.getByLabelText(/^Id/)).toBeDisabled();
  });

  it("can export to a chosen file", async () => {
    const user = userEvent.setup();
    await openExport();
    mockDialogs.saveAddon.mockResolvedValue("D:/share/demo.cfaddon");
    mockApi.exportAddon.mockRejectedValue({ code: "validation", message: "D:/share/demo.cfaddon already exists; choose another name or a higher version" });
    await user.click(screen.getByRole("button", { name: "Export to…" }));
    expect(mockApi.exportAddon).toHaveBeenCalledWith(request(), "D:/share/demo.cfaddon");
    expect(await screen.findByText(/already exists/)).toBeInTheDocument();
    expect(within(screen.getByLabelText("Export check")).getByRole("button", { name: "Export to…" })).toBeEnabled();
  });
});
