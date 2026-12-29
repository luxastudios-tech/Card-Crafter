import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { config, info, projectView } from "./test/fixtures";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";
import type { SetupSnapshot, UpdatePlan, UpdateReport } from "./api/types";
import { effectLibrary } from "./test/effectLibrary";
import { reloadEffectLibrary } from "./effects/library";

const mockApi = vi.hoisted(() => ({
  getAppInfo: vi.fn(),
  getConfig: vi.fn(),
  currentProject: vi.fn(),
  listAssets: vi.fn(),
  getSetup: vi.fn(),
  saveSetupItem: vi.fn(),
  setupItemUsages: vi.fn(),
  deleteSetupItem: vi.fn(),
  reorderSetupItems: vi.fn(),
  saveRules: vi.fn(),
  addDemoContent: vi.fn(),
  removeDemoContent: vi.fn(),
  promoteDemoContent: vi.fn(),
  demoUpdateCheck: vi.fn(),
  planDemoUpdate: vi.fn(),
  previewDemoUpdate: vi.fn(),
  updateDemoContent: vi.fn(),
  listCards: vi.fn(),
  queryCards: vi.fn(),
  importAssets: vi.fn(),
  effectLibrary: vi.fn(),
  logFrontendError: vi.fn(),
}));

vi.mock("./api/client", async (orig) => {
  const actual = await orig<typeof import("./api/client")>();
  return { ...actual, api: mockApi };
});
const mockDialogs = vi.hoisted(() => ({ pickRuleset: vi.fn(), saveRuleset: vi.fn(), pickFiles: vi.fn() }));
vi.mock("./api/dialogs", () => ({ dialogs: mockDialogs }));

import { App } from "./App";

const emptySnapshot = (): SetupSnapshot => ({
  cardTypes: [],
  elements: [],
  resources: [],
  keywords: [],
  requirements: [],
  rarities: [],
  cardSets: [],
  scenarios: [],
  templates: [],
  templateInfo: [],
  templateVersions: [],
  visualEffects: [],
  aiOpponents: [],
  rules: {
    players: 2,
    zones: [],
    phases: [],
    setup: { startingHand: 5, firstPlayer: "random", firstTurnDraw: false },
    turn: { drawPerTurn: 1, maxHandSize: null },
    winConditions: [],
    deck: { minSize: 0, maxSize: null, maxCopies: null, maxCopiesByRarity: {} },
  },
  rulesConfigured: false,
  cardCount: 0,
  trashCount: 0,
  icons: [],
  problems: [],
});

beforeEach(() => {
  localStorage.clear();
  Object.values(mockApi).forEach((f) => f.mockReset());
  Object.values(mockDialogs).forEach((f) => f.mockReset());
  mockApi.getAppInfo.mockResolvedValue(info);
  mockApi.getConfig.mockResolvedValue(config);
  mockApi.currentProject.mockResolvedValue(projectView);
  mockApi.listAssets.mockResolvedValue([]);
  mockApi.getSetup.mockResolvedValue(demoSnapshot());
  mockApi.listCards.mockResolvedValue(demoCards());
  mockApi.effectLibrary.mockResolvedValue(effectLibrary);
  mockApi.logFrontendError.mockResolvedValue(undefined);
  mockApi.demoUpdateCheck.mockResolvedValue({ available: false, installedVersion: "0.1.0", appVersion: "0.1.0", changes: 0 });
  localStorage.clear();
  reloadEffectLibrary();
});

const demoPlan = (): UpdatePlan => ({
  report: { path: "demo.cfaddon", status: "valid", problems: [], warnings: [] } as unknown as UpdatePlan["report"],
  fromVersion: "0.1.0",
  toVersion: "0.2.0",
  downgrade: false,
  unchanged: 120,
  blockers: [],
  rows: [
    { key: "card.ember-scout", kind: "card", name: "Ember Scout", status: "updated", message: "Updated: you had not changed it.", choices: [] },
    {
      key: "card.spark-archer",
      kind: "card",
      name: "Spark Archer",
      status: "keptMine",
      message: "You changed this demo card, so the update leaves it as it is.",
      choices: [],
    },
    { key: "card.ember-recruit", kind: "card", name: "Ember Recruit", status: "added", message: "New sample card in version 0.2.0.", choices: [] },
  ],
});

const demoReport = (preview: boolean): UpdateReport => ({
  addonId: "cardforge.demo",
  name: "Demo content",
  fromVersion: "0.1.0",
  toVersion: "0.2.0",
  preview,
  updated: [],
  kept: ['card "Spark Archer" (your changes)'],
  added: [],
  removed: [],
  detached: [],
  skipped: [],
  templatesPublished: [],
  effectsUpdated: [],
  effectsAdded: [],
  assetsAdded: 0,
  cardsUpdated: 1,
  cardsAdded: 1,
  rules: "",
  warnings: [],
});

describe("demo content updates", () => {
  it("offers nothing when there is no newer demo content", async () => {
    await openSetup();
    await screen.findByRole("list", { name: "Card types list" });
    expect(mockApi.demoUpdateCheck).toHaveBeenCalled();
    expect(screen.queryByRole("button", { name: "Update demo content…" })).not.toBeInTheDocument();
    expect(screen.queryByText(/newer demo content/)).not.toBeInTheDocument();
  });

  it("offers newer demo content without forcing it, and Not now stays dismissed", async () => {
    const user = userEvent.setup();
    mockApi.demoUpdateCheck.mockResolvedValue({ available: true, installedVersion: "0.1.0", appVersion: "0.2.0", changes: 2 });
    await openSetup();
    expect(await screen.findByText(/newer demo content \(2 changes\)/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Not now" }));
    expect(screen.queryByText(/newer demo content/)).not.toBeInTheDocument();
    expect(mockApi.planDemoUpdate).not.toHaveBeenCalled();
    // The update stays available from the header.
    expect(screen.getByRole("button", { name: "Update demo content…" })).toBeInTheDocument();
    expect(localStorage.getItem("cardforge.demoUpdate.notNow.p1")).toBe("0.2.0");
  });

  it("previews the update, then updates only after the person asks", async () => {
    const user = userEvent.setup();
    mockApi.demoUpdateCheck.mockResolvedValue({ available: true, installedVersion: "0.1.0", appVersion: "0.2.0", changes: 2 });
    mockApi.planDemoUpdate.mockResolvedValue(demoPlan());
    mockApi.previewDemoUpdate.mockResolvedValue(demoReport(true));
    mockApi.updateDemoContent.mockResolvedValue(demoReport(false));
    await openSetup();
    await user.click(await screen.findByRole("button", { name: "Update demo content…" }));
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText(/Only demo items you haven.t changed are updated/)).toBeInTheDocument();
    expect(within(dialog).getByText("Spark Archer")).toBeInTheDocument();
    // An edited demo card offers no choice that could replace it.
    expect(within(dialog).queryByRole("combobox")).not.toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Preview" }));
    expect(mockApi.previewDemoUpdate).toHaveBeenCalledWith({ choices: {}, confirmed: true });
    expect(mockApi.updateDemoContent).not.toHaveBeenCalled();
    await user.click(within(dialog).getByRole("button", { name: "Update" }));
    expect(mockApi.updateDemoContent).toHaveBeenCalledWith({ choices: {}, confirmed: false });
    expect(await within(dialog).findByText("The demo content is updated to 0.2.0.")).toBeInTheDocument();
  });
});

async function openSetup() {
  window.location.hash = "#/setup";
  render(<App />);
  await screen.findByRole("heading", { name: "Game setup", level: 1 });
}

describe("game setup", () => {
  it("lists demo card types with a Demo badge and shows the first one", async () => {
    await openSetup();
    const list = await screen.findByRole("list", { name: "Card types list" });
    expect(within(list).getByText("Unit")).toBeInTheDocument();
    expect(within(list).getAllByText("Demo")).toHaveLength(4);
    expect(screen.getByDisplayValue("Unit")).toBeInTheDocument();
    expect(screen.getByDisplayValue("Attack")).toBeInTheDocument();
  });

  it("has a tab for every setup category", async () => {
    await openSetup();
    const tabs = screen.getByRole("tablist", { name: "Setup sections" });
    for (const t of ["Card types", "Elements", "Resources", "Keywords", "Summoning", "Rarities", "Rules"]) {
      expect(within(tabs).getByRole("tab", { name: new RegExp(t) })).toBeInTheDocument();
    }
  });

  it("creates a new element through the core", async () => {
    const user = userEvent.setup();
    await openSetup();
    await user.click(screen.getByRole("tab", { name: /Elements/ }));
    await user.click(await screen.findByRole("button", { name: "New element" }));
    await user.type(screen.getByLabelText("Name"), "Air");
    await user.type(screen.getByLabelText("Interaction against Earth"), "strong");
    mockApi.saveSetupItem.mockResolvedValue({ id: "new-id", kind: "element", name: "Air" });
    await user.click(screen.getByRole("button", { name: "Create element" }));
    expect(mockApi.saveSetupItem).toHaveBeenCalledTimes(1);
    const [kind, item] = mockApi.saveSetupItem.mock.calls[0];
    expect(kind).toBe("element");
    expect(item.id).toBeNull();
    expect(item.name).toBe("Air");
    const earth = demoSnapshot().elements.find((e) => e.name === "Earth")!;
    expect(item.data.relations).toEqual({ [earth.id]: "strong" });
  });

  it("uploads an icon straight from the icon dropdown", async () => {
    const user = userEvent.setup();
    await openSetup();
    await user.click(screen.getByRole("tab", { name: /Elements/ }));
    await user.click(await screen.findByRole("button", { name: "New element" }));
    const icon = screen.getByRole("combobox", { name: "Icon" });
    expect(within(icon).getAllByRole("option")[0]).toHaveTextContent("Upload image…");
    const asset = { id: "a-1", kind: "icons", relativePath: "assets/icons/wind.png", originalFilename: "wind.png", sha256: "x", sizeBytes: 1, mime: "image/png", importedAt: "2026-01-01" };
    mockDialogs.pickFiles.mockResolvedValue(["C:/pics/wind.png"]);
    mockApi.importAssets.mockResolvedValue([{ source: "C:/pics/wind.png", outcome: { status: "imported", asset }, error: null }]);
    mockApi.listAssets.mockResolvedValue([asset]);
    await user.selectOptions(icon, "Upload image…");
    expect(mockApi.importAssets).toHaveBeenCalledWith(["C:/pics/wind.png"], "icons", "rename", false);
    expect(await screen.findByRole("option", { name: "wind.png (icons)", selected: true })).toBeInTheDocument();
  });

  it("keeps the icon unchanged when the upload is cancelled", async () => {
    const user = userEvent.setup();
    await openSetup();
    await user.click(screen.getByRole("tab", { name: /Elements/ }));
    await user.click(await screen.findByRole("button", { name: "New element" }));
    mockDialogs.pickFiles.mockResolvedValue([]);
    const icon = screen.getByRole("combobox", { name: "Icon" });
    await user.selectOptions(icon, "Upload image…");
    expect(mockApi.importAssets).not.toHaveBeenCalled();
    expect(icon).toHaveValue("");
  });

  it("shows save errors from the core", async () => {
    const user = userEvent.setup();
    await openSetup();
    await user.click(screen.getByRole("tab", { name: /Rarities/ }));
    await user.click(await screen.findByRole("button", { name: "New rarity" }));
    await user.type(screen.getByLabelText("Name"), "Common");
    mockApi.saveSetupItem.mockRejectedValue({ code: "already_exists", message: 'a rarity named "Common" already exists' });
    await user.click(screen.getByRole("button", { name: "Create rarity" }));
    expect(await screen.findByText(/already exists/)).toBeInTheDocument();
  });

  it("explains why an item in use cannot be deleted", async () => {
    const user = userEvent.setup();
    await openSetup();
    await user.click(screen.getByRole("tab", { name: /Resources/ }));
    mockApi.setupItemUsages.mockResolvedValue([
      { sourceKind: "requirement", sourceId: "x", sourceName: "Pay the Energy cost", detail: "resource condition", blocking: true },
    ]);
    await user.click(await screen.findByRole("button", { name: "Delete" }));
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText(/Can't delete "Energy"/)).toBeInTheDocument();
    expect(within(dialog).getByText("Pay the Energy cost")).toBeInTheDocument();
    expect(mockApi.deleteSetupItem).not.toHaveBeenCalled();
  });

  it("asks before deleting an unused item", async () => {
    const user = userEvent.setup();
    await openSetup();
    await user.click(screen.getByRole("tab", { name: /Keywords/ }));
    mockApi.setupItemUsages.mockResolvedValue([]);
    mockApi.deleteSetupItem.mockResolvedValue({ deleted: "Swift", cleaned: [] });
    await user.click(await screen.findByRole("button", { name: "Delete" }));
    const dialog = await screen.findByRole("dialog");
    await user.click(within(dialog).getByRole("button", { name: "Delete" }));
    expect(mockApi.deleteSetupItem).toHaveBeenCalledWith("keyword", expect.any(String), true);
  });

  it("adds a common keyword with a ready-made behavior", async () => {
    const user = userEvent.setup();
    await openSetup();
    await user.click(screen.getByRole("tab", { name: /Keywords/ }));
    mockApi.saveSetupItem.mockImplementation(async (_k: string, item: { id: string | null; name: string }) => ({ id: item.id ?? "kw-new", kind: "keyword", name: item.name }));
    await user.selectOptions(await screen.findByLabelText("Common keyword"), "trample");
    expect(screen.getByText(/past lethal to a card hits/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Add Trample" }));
    const [kind, item] = mockApi.saveSetupItem.mock.calls[0];
    expect(kind).toBe("keyword");
    expect(item.name).toBe("Trample");
    expect(item.data.behavior[0].steps[0].effect).toBe("cardforge.trample");
    expect(item.data.behavior[0].steps[0].params.resource).toBeTruthy();

    // Flying names itself once it has an id.
    mockApi.saveSetupItem.mockClear();
    await user.selectOptions(await screen.findByLabelText("Common keyword"), "flying");
    await user.click(screen.getByRole("button", { name: "Add Flying" }));
    await waitFor(() => expect(mockApi.saveSetupItem).toHaveBeenCalledTimes(2));
    const second = mockApi.saveSetupItem.mock.calls[1][1];
    expect(second.id).toBe("kw-new");
    expect(second.data.behavior[0].steps[0].params).toMatchObject({ what: "beBlocked", unlessKeyword: "kw-new" });
  });

  it("builds summoning conditions visually", async () => {
    await openSetup();
    const user = userEvent.setup();
    await user.click(screen.getByRole("tab", { name: /Summoning/ }));
    await user.click(await screen.findByRole("button", { name: /^Fire attunement/ }));
    // The demo requirement is an "all of" group with two conditions.
    const selects = screen.getAllByLabelText("Condition") as HTMLSelectElement[];
    expect(selects.map((s) => s.value)).toEqual(["all", "cardCount", "resourceAtLeast"]);
  });

  it("sets an element's pool or pays it with a resource", async () => {
    const user = userEvent.setup();
    await openSetup();
    await user.click(screen.getByRole("tab", { name: /Elements/ }));
    await user.click(await screen.findByRole("button", { name: "New element" }));
    await user.type(screen.getByLabelText("Name"), "Air");
    await user.clear(screen.getByLabelText("Starting amount"));
    await user.type(screen.getByLabelText("Starting amount"), "2");
    await user.type(screen.getByLabelText("Maximum (blank = none)"), "5");
    await user.selectOptions(screen.getByLabelText("Pool empties"), "At the start of End (active player)");
    mockApi.saveSetupItem.mockResolvedValue({ id: "new-id", kind: "element", name: "Air" });
    await user.click(screen.getByRole("button", { name: "Create element" }));
    expect(mockApi.saveSetupItem.mock.calls[0][1].data.pool).toEqual({ starting: 2, max: 5, emptyAtPhase: "end" });

    await user.selectOptions(screen.getByLabelText("Pay this element with"), "The Energy resource");
    expect(screen.queryByLabelText("Starting amount")).not.toBeInTheDocument();
  });

  it("chooses how element costs are paid, including a custom payment effect", async () => {
    const user = userEvent.setup();
    await openSetup();
    await user.click(screen.getByRole("tab", { name: "Rules" }));
    await user.click(screen.getByRole("button", { name: "Expand all" }));
    // Every section opens: none is missing from the list "Expand all" uses.
    expect(document.querySelectorAll('.rules-section-head[aria-expanded="false"]').length).toBe(0);
    const method = await screen.findByLabelText("How element costs are paid");
    await user.selectOptions(method, "Move cards of that element (for example, discard them)");
    expect(screen.getByLabelText("From zone")).toHaveValue("field");
    expect(screen.getByLabelText("To zone")).toHaveValue("discard");
    await user.selectOptions(method, "Custom (described, or checked by a payment effect)");
    await user.type(screen.getByPlaceholderText(/Exile cards/), "Exile them");
    await user.selectOptions(screen.getByLabelText("Checked and paid by"), "Exile from discard");
    await user.selectOptions(screen.getByLabelText("From zone"), "Discard pile");
    mockApi.saveRules.mockResolvedValue(undefined);
    await user.click(screen.getByRole("button", { name: "Save rules" }));
    expect(mockApi.saveRules.mock.calls[0][0].elementPayment).toEqual({ method: "custom", description: "Exile them", effectId: "pixxel.exile-payment", params: { zone: "discard" } });
  });

  it("turns on tapping cards automatically for pool payments", async () => {
    const user = userEvent.setup();
    await openSetup();
    await user.click(screen.getByRole("tab", { name: "Rules" }));
    await user.click(screen.getByRole("button", { name: "Expand all" }));
    await screen.findByLabelText("How element costs are paid");
    await user.click(screen.getByLabelText("Tap cards for what the pool is missing (such as lands)"));
    expect(screen.getByText(/Cards that make one element go first/)).toBeInTheDocument();
    mockApi.saveRules.mockResolvedValue(undefined);
    await user.click(screen.getByRole("button", { name: "Save rules" }));
    expect(mockApi.saveRules.mock.calls[0][0].elementPayment).toEqual({ method: "pool", autoTap: true });
  });

  it("sets where a card type goes after it is played", async () => {
    const user = userEvent.setup();
    await openSetup();
    await user.click(await screen.findByRole("button", { name: /^Spell/ }));
    const after = await screen.findByLabelText("After it is played");
    expect(after).toHaveValue("discard");
    await user.selectOptions(after, "It stays where it was played");
    mockApi.saveSetupItem.mockResolvedValue({ id: "x", kind: "cardType", name: "Spell" });
    await user.click(screen.getByRole("button", { name: "Save" }));
    expect(mockApi.saveSetupItem.mock.calls[0][1].data.afterPlay).toBeUndefined();
  });

  it("keeps a card type out of decks and the collection", async () => {
    const user = userEvent.setup();
    await openSetup();
    await user.click(await screen.findByRole("button", { name: /^Spell/ }));
    const box = await screen.findByRole("checkbox", { name: "Keep these cards out of decks and the collection" });
    expect(box).not.toBeChecked();
    await user.click(box);
    mockApi.saveSetupItem.mockResolvedValue({ id: "x", kind: "cardType", name: "Spell" });
    await user.click(screen.getByRole("button", { name: "Save" }));
    expect(mockApi.saveSetupItem.mock.calls[0][1].data.restrictions.keptOut).toBe(true);
  });

  it("groups the rules into collapsible sections and remembers which are open", async () => {
    const user = userEvent.setup();
    await openSetup();
    await user.click(screen.getByRole("tab", { name: "Rules" }));
    // Only the first section starts open; the others show a summary line.
    expect(await screen.findByLabelText("Starting hand")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Add zone" })).toBeNull();
    const zones = screen.getByRole("button", { name: /^Zones/ });
    expect(zones).toHaveAttribute("aria-expanded", "false");
    expect(zones).toHaveTextContent(/\d+ zones/);
    expect(screen.getByRole("button", { name: /Deck building/ })).toHaveTextContent(/cards/);
    await user.click(zones);
    expect(screen.getByRole("button", { name: "Add zone" })).toBeInTheDocument();
    expect(JSON.parse(localStorage.getItem("cardforge.rulesSections")!)).toEqual(["players", "zones"]);
    await user.click(screen.getByRole("button", { name: /Players and drawing/ }));
    expect(screen.queryByLabelText("Starting hand")).toBeNull();
    await user.click(screen.getByRole("button", { name: "Expand all" }));
    expect(screen.getByLabelText("Starting hand")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Collapse all" }));
    expect(screen.queryByRole("button", { name: "Add zone" })).toBeNull();
  });

  it("hides element costs until the game has elements", async () => {
    const user = userEvent.setup();
    mockApi.getSetup.mockResolvedValue(emptySnapshot());
    await openSetup();
    await user.click(screen.getByRole("tab", { name: "Rules" }));
    await screen.findByRole("button", { name: /Players and drawing/ });
    expect(screen.queryByRole("button", { name: /Element costs/ })).toBeNull();
  });

  it("edits and saves the game rules", async () => {
    const user = userEvent.setup();
    await openSetup();
    await user.click(screen.getByRole("tab", { name: "Rules" }));
    await user.click(screen.getByRole("button", { name: "Expand all" }));
    const hand = await screen.findByLabelText("Starting hand");
    await user.clear(hand);
    await user.type(hand, "7");
    await user.selectOptions(screen.getByLabelText("Draw phase"), "Draw");
    expect(screen.getByLabelText("Checked field")).toHaveValue("health");
    await user.click(screen.getByRole("button", { name: "Add check" }));
    const fields = screen.getAllByLabelText("Checked field");
    await user.selectOptions(fields[1], "Attack");
    mockApi.saveRules.mockResolvedValue(undefined);
    await user.click(screen.getByRole("button", { name: "Save rules" }));
    expect(mockApi.saveRules.mock.calls[0][0].setup.startingHand).toBe(7);
    expect(mockApi.saveRules.mock.calls[0][0].turn.drawPhase).toBe("draw");
    expect(mockApi.saveRules.mock.calls[0][0].stateChecks[1]).toEqual({ description: "", field: "attack", atOrBelow: 0, moveTo: "discard" });
    expect(mockApi.saveRules.mock.calls[0][0].zones).toHaveLength(6);
  });

  it("turns a resource off or onto its demo settings, and sets combat rules", async () => {
    const user = userEvent.setup();
    await openSetup();
    await user.click(screen.getByRole("tab", { name: "Rules" }));
    expect(screen.getByRole("button", { name: /Resources in matches/ })).toHaveTextContent("all on");
    expect(screen.getByRole("button", { name: /Combat/ })).toHaveTextContent("attack creatures and players · blocking on");
    await user.click(screen.getByRole("button", { name: "Expand all" }));
    const energy = screen.getByLabelText("Energy in matches");
    expect(within(energy).getByRole("option", { name: /Demo energy: starts at 0, \+2 each turn, up to 10/ })).toBeInTheDocument();
    await user.selectOptions(energy, "off");
    await user.selectOptions(screen.getByLabelText("Health in matches"), "demo");
    // The demo's Unit type marks its two attacks and its blocker.
    expect(screen.getByText(/Card types and keywords have 2 attacks and 1 with a blocker/)).toBeInTheDocument();
    await user.selectOptions(screen.getByLabelText("What can be attacked"), "players");
    await user.click(screen.getByLabelText("Defenders may block attacks with their creatures"));
    await user.click(screen.getByLabelText(/pop-up in the middle of the screen/));
    mockApi.saveRules.mockResolvedValue(undefined);
    await user.click(screen.getByRole("button", { name: "Save rules" }));
    const saved = mockApi.saveRules.mock.calls[0][0];
    expect(saved.resourceModes).toEqual({ "cf0de002-0000-4000-8000-000000000001": "off", "cf0de002-0000-4000-8000-000000000002": "demo" });
    expect(saved.combat).toEqual({ attackCards: false, attackPlayers: true, blocking: false });
    // The demo turns pop-ups on; the box was unticked.
    expect(saved.table?.centerPopups).toBeUndefined();
  });

  it("sets manual drawing and face-down rules", async () => {
    const user = userEvent.setup();
    await openSetup();
    await user.click(screen.getByRole("tab", { name: "Rules" }));
    await user.click(screen.getByRole("button", { name: "Expand all" }));
    await user.selectOptions(await screen.findByLabelText("Draw mode"), "manual");
    await user.click(screen.getByLabelText("Draw any cards left when the draw phase ends"));
    expect(screen.getByText(/Cards they do not draw are skipped/)).toBeInTheDocument();
    await user.click(screen.getByLabelText(/Players may reveal/));
    mockApi.saveRules.mockResolvedValue(undefined);
    await user.click(screen.getByRole("button", { name: "Save rules" }));
    const saved = mockApi.saveRules.mock.calls[0][0];
    expect(saved.turn).toMatchObject({ drawMode: "manual", drawRequired: false });
    expect(saved.faceDown).toEqual({ enabled: true, reveal: false });
  });

  it("sets mulligans, a going-second bonus, opening deals, first-turn skips, words for states and new win conditions", async () => {
    const user = userEvent.setup();
    await openSetup();
    await user.click(screen.getByRole("tab", { name: "Rules" }));
    await user.click(screen.getByRole("button", { name: "Expand all" }));
    await user.click(await screen.findByLabelText(/Players may mulligan/));
    const max = screen.getByLabelText("Most mulligans per player");
    await user.clear(max);
    await user.type(max, "2");
    await user.clear(screen.getByLabelText("Cards fewer each time"));
    await user.type(screen.getByLabelText("Cards fewer each time"), "1");
    await user.click(screen.getByLabelText("The first mulligan is free (full hand)"));
    expect(screen.getByText(/drawing 7, then 6 cards/)).toBeInTheDocument();
    await user.clear(screen.getByLabelText("Extra cards in the opening hand"));
    await user.type(screen.getByLabelText("Extra cards in the opening hand"), "1");
    await user.click(screen.getByRole("button", { name: "Add opening deal" }));
    await user.selectOptions(screen.getByLabelText("Opening deal zone"), "Leader zone");
    await user.click(within(screen.getByTestId("opening-deal")).getByLabelText("Face down"));
    await user.type(screen.getByLabelText("Word for tapped"), "Exhausted");
    await user.selectOptions(screen.getByLabelText("Main on the first turn"), "firstPlayer");

    await user.click(screen.getByRole("button", { name: "Add win condition" }));
    const kinds = screen.getAllByLabelText("Condition").filter((el) => within(el).queryByText("The match ends after a number of turns"));
    await user.selectOptions(kinds[kinds.length - 1], "turnLimit");
    await user.selectOptions(screen.getByLabelText("Turn limit winner"), "The player with the most Health");
    await user.click(screen.getByRole("button", { name: "Add win condition" }));
    const again = screen.getAllByLabelText("Condition").filter((el) => within(el).queryByText("The match ends after a number of turns"));
    await user.selectOptions(again[again.length - 1], "condition");
    await user.selectOptions(screen.getByLabelText("Win or lose"), "lose");

    mockApi.saveRules.mockResolvedValue(undefined);
    await user.click(screen.getByRole("button", { name: "Save rules" }));
    const saved = mockApi.saveRules.mock.calls[0][0];
    expect(saved.setup.mulligan).toEqual({ max: 2, fewerEachTime: 1, freeFirst: true });
    expect(saved.setup.laterPlayerCards).toBe(1);
    expect(saved.setup.openingDeals).toEqual([{ zone: "command", count: 1, faceDown: true }]);
    expect(saved.terms).toEqual({ tapped: "Exhausted" });
    expect(saved.phases.find((p: { id: string }) => p.id === "main").skipFirstTurn).toBe("firstPlayer");
    const health = mockApi.saveRules.mock.calls[0][0].winConditions.find((w: { type: string }) => w.type === "turnLimit");
    expect(health.turns).toBe(20);
    expect(health.resourceId).toBeTruthy();
    expect(saved.winConditions.at(-1)).toMatchObject({ type: "condition", result: "lose", condition: { type: "cardCount", zone: "field", count: 5 } });
  });

  it("sets how a card type and a keyword are played", async () => {
    const user = userEvent.setup();
    await openSetup();
    await user.click(await screen.findByRole("button", { name: /^Spell/ }));
    await user.selectOptions(await screen.findByLabelText("Played face up or down"), "down");
    mockApi.saveSetupItem.mockResolvedValue({ id: "x", kind: "cardType", name: "Spell" });
    await user.click(screen.getByRole("button", { name: "Save" }));
    expect(mockApi.saveSetupItem.mock.calls[0][1].data.playFace).toBe("down");
  });

  it("shows a card type's innate abilities, abilities that tap, and plays per turn", async () => {
    const user = userEvent.setup();
    await openSetup();
    await user.click(await screen.findByRole("button", { name: /^Land/ }));
    const innate = await screen.findByRole("group", { name: "Innate abilities" });
    expect(within(innate).getByRole("button", { name: /Tap for an element/ })).toBeInTheDocument();
    expect(within(innate).getByText("Tap: add 1 of this land's element to your pool.")).toBeInTheDocument();
    const plays = screen.getByLabelText(/Plays per turn for each player/);
    expect(plays).toHaveValue(1);
    await user.clear(plays);
    await user.click(screen.getByLabelText("Using an ability taps the card (it must be untapped to use one)"));
    mockApi.saveSetupItem.mockResolvedValue({ id: "x", kind: "cardType", name: "Land" });
    await user.click(screen.getByRole("button", { name: "Save" }));
    const data = mockApi.saveSetupItem.mock.calls[0][1].data;
    expect(data.restrictions.maxPlaysPerTurn).toBeUndefined();
    expect(data.abilitiesTap).toBe(true);
    expect(data.abilities).toHaveLength(1);
  });

  it("sets deck-building limits and custom deck rules", async () => {
    const user = userEvent.setup();
    await openSetup();
    await user.click(screen.getByRole("tab", { name: "Rules" }));
    await user.click(screen.getByRole("button", { name: "Expand all" }));
    // The first "Fire" box is "elements decks may use"; the leader rule has its own.
    await user.click((await screen.findAllByRole("checkbox", { name: "Fire" }))[0]);
    await user.type(screen.getByLabelText("Most elements in one deck"), "2");
    await user.click(screen.getByRole("button", { name: "Add deck rule" }));
    const rule = screen.getByTestId("deck-rule");
    await user.type(within(rule).getByLabelText("Name"), "Spells");
    await user.selectOptions(within(rule).getByLabelText("Card type"), "Spell");
    await user.type(within(rule).getByLabelText("At most"), "3");
    mockApi.saveRules.mockResolvedValue(undefined);
    await user.click(screen.getByRole("button", { name: "Save rules" }));
    const deck = mockApi.saveRules.mock.calls[0][0].deck;
    expect(deck.allowedElements).toEqual(["cf0de003-0000-4000-8000-000000000001"]);
    expect(deck.maxElements).toBe(2);
    expect(deck.custom).toEqual([{ name: "Spells", filter: { cardTypeId: "cf0de006-0000-4000-8000-000000000002" }, min: null, max: 3 }]);
  });

  it("makes a deck rule that every card must match, with several kinds of cards", async () => {
    const user = userEvent.setup();
    await openSetup();
    await user.click(screen.getByRole("tab", { name: "Rules" }));
    await user.click(screen.getByRole("button", { name: "Expand all" }));
    await user.click(screen.getByRole("button", { name: "Add deck rule" }));
    const rule = screen.getByTestId("deck-rule");
    await user.type(within(rule).getByLabelText("Name"), "Thief cards");
    await user.selectOptions(within(rule).getByLabelText("Counts cards by"), "elementId");
    await user.selectOptions(within(rule).getByLabelText("Element"), "Fire");
    await user.click(within(rule).getByRole("button", { name: "+ Or another kind of card" }));
    const or = within(rule).getByTestId("deck-rule-or");
    await user.selectOptions(within(or).getByLabelText("or by"), "tag");
    await user.type(within(or).getByLabelText("Tag"), "Raccoon");
    await user.click(within(rule).getByRole("checkbox", { name: "Every card must be one of these" }));
    expect(within(rule).queryByLabelText("At most")).not.toBeInTheDocument();
    mockApi.saveRules.mockResolvedValue(undefined);
    await user.click(screen.getByRole("button", { name: "Save rules" }));
    expect(mockApi.saveRules.mock.calls[0][0].deck.custom).toEqual([
      { name: "Thief cards", filter: { elementId: "cf0de003-0000-4000-8000-000000000001" }, min: null, max: null, orFilters: [{ tag: "Raccoon" }], everyCard: true },
    ]);
  });

  it("keeps a leader in its zone with \"Never leaves that zone\"", async () => {
    const user = userEvent.setup();
    await openSetup();
    await user.click(screen.getByRole("tab", { name: "Rules" }));
    await user.click(screen.getByRole("button", { name: "Expand all" }));
    const box = await screen.findByTestId("leader-rule");
    await user.click(within(box).getByRole("checkbox", { name: "Never leaves that zone" }));
    expect(within(box).queryByRole("checkbox", { name: "Can be played from there" })).not.toBeInTheDocument();
    expect(box).toHaveTextContent("Works while this card is in");
    mockApi.saveRules.mockResolvedValue(undefined);
    await user.click(screen.getByRole("button", { name: "Save rules" }));
    const leader = mockApi.saveRules.mock.calls[0][0].deck.leader;
    expect(leader.stays).toBe(true);
    expect(leader.playableFromStart).toBeUndefined();
  });

  it("sets a leader rule with eligibility, element matching and exceptions", async () => {
    const user = userEvent.setup();
    await openSetup();
    await user.click(screen.getByRole("tab", { name: "Rules" }));
    await user.click(screen.getByRole("button", { name: "Expand all" }));
    // The demo rules already have a Leader rule (Legendary, Leader zone, matching elements).
    const box = await screen.findByTestId("leader-rule");
    expect(within(box).getByRole("checkbox", { name: /Each deck has a leader card/ })).toBeChecked();
    const name = within(box).getByLabelText("Name for the leader");
    await user.clear(name);
    await user.type(name, "Commander");
    const tags = within(box).getByLabelText(/Tags it must have/);
    expect(tags).toHaveValue("Legendary");
    await user.type(tags, ", Hero");
    await user.tab();
    await user.click(within(within(box).getByLabelText("Commander card types")).getByRole("checkbox", { name: "Unit" }));
    await user.selectOptions(within(box).getByLabelText(/starts the match in/), "Field");
    expect(within(box).getByRole("checkbox", { name: "Can be played from there" })).toBeChecked();
    expect(within(box).getByRole("checkbox", { name: "Every card must match the Commander's elements" })).toBeChecked();
    await user.click(within(within(box).getByLabelText("Always allowed elements")).getByRole("checkbox", { name: "Shadow" }));
    // Leader stats are off by default and say so.
    const stats = within(box).getByRole("checkbox", { name: "Leaders can set player stats" });
    expect(stats).not.toBeChecked();
    expect(box).toHaveTextContent("every Commander plays with the game's normal numbers");
    await user.click(stats);
    mockApi.saveRules.mockResolvedValue(undefined);
    await user.click(screen.getByRole("button", { name: "Save rules" }));
    expect(mockApi.saveRules.mock.calls[0][0].deck.leader).toEqual({
      label: "Commander",
      eligible: { tags: ["Legendary", "Hero"], cardTypeIds: ["cf0de006-0000-4000-8000-000000000001"] },
      startZone: "field",
      playableFromStart: true,
      matchElements: true,
      onlyElementCosts: true,
      alwaysAllowedElements: ["cf0de003-0000-4000-8000-000000000005"],
      leaderStats: true,
    });
  });

  it("adds demo content to an empty project", async () => {
    const user = userEvent.setup();
    mockApi.getSetup.mockResolvedValueOnce(emptySnapshot());
    await openSetup();
    expect(await screen.findByText(/None yet/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Remove demo content" })).toBeDisabled();
    mockApi.addDemoContent.mockResolvedValue({ added: ["a", "b"], replaced: [], keptExisting: [], rules: "Game rules imported.", cardsAdded: 8, cardsSkipped: [], warnings: [] });
    await user.click(screen.getByRole("button", { name: "Add demo content" }));
    expect(await screen.findByText(/8 demo cards/)).toBeInTheDocument();
    expect(await screen.findByRole("list", { name: "Card types list" })).toHaveTextContent("Unit");
  });

  it("removes demo content only after confirmation", async () => {
    const user = userEvent.setup();
    await openSetup();
    await user.click(screen.getByRole("button", { name: "Remove demo content" }));
    const dialog = await screen.findByRole("dialog");
    expect(mockApi.removeDemoContent).not.toHaveBeenCalled();
    mockApi.removeDemoContent.mockResolvedValue({ removed: ["x"], kept: [], rulesRemoved: true });
    await user.click(within(dialog).getByRole("button", { name: "Remove demo content" }));
    expect(mockApi.removeDemoContent).toHaveBeenCalledWith(true);
  });

  it("keeps the demo content as the project's own after confirmation", async () => {
    const user = userEvent.setup();
    await openSetup();
    await user.click(screen.getByRole("button", { name: "Keep demo content…" }));
    const dialog = await screen.findByRole("dialog");
    expect(dialog).toHaveTextContent("lose the Demo mark");
    expect(mockApi.promoteDemoContent).not.toHaveBeenCalled();
    mockApi.promoteDemoContent.mockResolvedValue({ items: 37, cards: 119, decks: 10, rules: true });
    await user.click(within(dialog).getByRole("button", { name: "Keep it as my own" }));
    expect(mockApi.promoteDemoContent).toHaveBeenCalledWith(true);
    expect(await screen.findByText(/37 setup items, 119 cards and 10 decks, and the game rules/)).toBeInTheDocument();
  });

  it("makes visual effects next to card types, from a preset", async () => {
    const user = userEvent.setup();
    await openSetup();
    await user.click(screen.getByRole("tab", { name: /Visual effects/ }));
    expect(await screen.findByRole("button", { name: /^Fireball/ })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "New visual effect" }));
    await user.type(screen.getByLabelText("Name"), "Frost nova");
    await user.selectOptions(screen.getByLabelText("Start from a preset"), "Ice shard");
    expect(screen.getByLabelText("Kind of layer 1")).toHaveValue("projectile");
    await user.click(screen.getByRole("button", { name: "Add a layer" }));
    await user.selectOptions(screen.getByLabelText("Kind of layer 3"), "ring");
    expect(screen.getByRole("button", { name: "Preview" })).toBeInTheDocument();
    mockApi.saveSetupItem.mockResolvedValue({ id: "x", kind: "visualEffect", name: "Frost nova" });
    await user.click(screen.getByRole("button", { name: "Create visual effect" }));
    const [kind, item] = mockApi.saveSetupItem.mock.calls[0];
    expect(kind).toBe("visualEffect");
    expect(item.data.layers.map((l: { kind: string }) => l.kind)).toEqual(["projectile", "particles", "ring"]);
    expect(item.data.layers[0].glyph).toBe("❄️");
  });

  it("gives a card type innate keywords and default visual effects", async () => {
    const user = userEvent.setup();
    await openSetup();
    await user.click(await screen.findByRole("button", { name: /^Unit/ }));
    const innate = await screen.findByRole("group", { name: "Innate keywords" });
    await user.click(within(innate).getByRole("checkbox", { name: "Guard" }));
    expect(screen.getByLabelText("When a card is played")).toHaveDisplayValue("Summon");
    expect(screen.getByLabelText("When an ability uses Deal damage")).toHaveDisplayValue("Strike");
    await user.selectOptions(screen.getByLabelText("When a card is destroyed"), "None");
    await user.selectOptions(screen.getByLabelText("Add a card action"), "Change an element pool");
    await user.click(screen.getByRole("button", { name: "Add action" }));
    await user.selectOptions(screen.getByLabelText("When an ability uses Change an element pool"), "Empower");
    mockApi.saveSetupItem.mockResolvedValue({ id: "x", kind: "cardType", name: "Unit" });
    await user.click(screen.getByRole("button", { name: "Save" }));
    const data = mockApi.saveSetupItem.mock.calls[0][1].data;
    const id = (n: string) => demoSnapshot().visualEffects.find((v) => v.name === n)!.id;
    expect(data.keywords).toEqual([demoSnapshot().keywords.find((k) => k.name === "Guard")!.id]);
    expect(data.visuals.destroyed).toBeUndefined();
    expect(data.visuals.played).toEqual({ effect: id("Summon") });
    expect(data.visuals.actions["cardforge.modify-pool"]).toEqual({ effect: id("Empower") });
  });
});
