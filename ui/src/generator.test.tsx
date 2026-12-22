import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { GeneratedCard, GenPreview, Recipe } from "./api/types";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";
import { effectLibrary } from "./test/effectLibrary";
import { config, info, projectView } from "./test/fixtures";

const mockApi = vi.hoisted(() => ({
  getAppInfo: vi.fn(),
  getConfig: vi.fn(),
  currentProject: vi.fn(),
  getSetup: vi.fn(),
  listCards: vi.fn(),
  listAssets: vi.fn(),
  queryCards: vi.fn(),
  effectLibrary: vi.fn(),
  generatorDefaultRecipe: vi.fn(),
  generatorPreview: vi.fn(),
  generatorReroll: vi.fn(),
  generatorCreate: vi.fn(),
  generatorBatches: vi.fn(),
  generatorUndoBatch: vi.fn(),
  generatorRecipes: vi.fn(),
  generatorSaveRecipe: vi.fn(),
  generatorCardNotes: vi.fn(),
  logFrontendError: vi.fn(),
}));
vi.mock("./api/client", async (orig) => {
  const actual = await orig<typeof import("./api/client")>();
  return { ...actual, api: mockApi };
});

import { App } from "./App";

const snap = demoSnapshot();
const unit = snap.cardTypes.find((t) => t.name === "Unit")!.id;
const fire = snap.elements.find((e) => e.name === "Fire")!.id;
const common = snap.rarities.find((r) => r.name === "Common")!.id;

function recipe(): Recipe {
  return {
    name: "New recipe",
    count: 20,
    cardTypes: [{ id: unit, weight: 1 }],
    elements: snap.elements.map((e) => ({ id: e.id, weight: 1 })),
    colorlessShare: 0,
    hybridShare: 0,
    maxElements: 2,
    hybridSets: [],
    keywords: [],
    keywordsPerCard: { min: 0, max: 1 },
    cost: { min: 1, max: 6, shape: "middle", weights: {}, ownElementShare: 0.5, resourceId: null },
    stats: [{ field: "attack", min: 0, max: 10, role: "strength", points: 1, fixed: 0 }],
    statLeans: [],
    power: { slider: 0, applyTo: "stats", base: 1, perCost: 2, calibrate: true, variety: "medium", hybridBonus: 0.5 },
    rarities: snap.rarities.map((r, i) => ({ id: r.id, weight: [60, 30, 10][i] ?? 1, bonus: 0.1 * i })),
    abilities: [{ pattern: "damage", weight: 1, amount: { min: 1, max: 3 }, target: "card", cardTypeIds: [], points: 0 }],
    abilitiesPerCard: { min: 0, max: 1 },
    abilityTargets: { playZoneId: null, cardTypeId: unit, damageField: "health", buffField: "attack", playerResourceId: null, gainResourceId: null },
    customAbilityShare: 0,
    customAbilityPoints: 2,
    tags: { field: "", values: [] },
    setId: null,
    names: { mode: "words", first: [], last: [] },
  };
}

function card(name: string, extra: Partial<GeneratedCard> = {}): GeneratedCard {
  return {
    slot: { cardTypeId: unit, rarityId: common, cost: 2, elementIds: [fire], needsAbility: false },
    cardTypeId: unit,
    name,
    values: { cost: { [fire]: 1, any: 1 }, element: [fire], attack: 2, health: 3, rarity: common },
    budget: 5,
    spent: 5,
    points: [
      { label: "Attack 2", points: 2 },
      { label: "Health 3", points: 3 },
    ],
    reserved: 0,
    flag: null,
    problems: [],
    ...extra,
  };
}

function preview(cards: GeneratedCard[]): GenPreview {
  return {
    seed: 42,
    cards,
    summary: { byCost: { "2": cards.length }, byElement: { [fire]: cards.length }, byRarity: { [common]: cards.length }, byType: { [unit]: cards.length }, hybrids: 0, averageBudget: 5, flagged: 0, withProblems: 0, needsAbility: 0 },
    calibration: [{ cardTypeId: unit, cards: 71, base: 1.4, perCost: 1.6, used: true }],
    warnings: ["Swift: no card took it"],
  };
}

beforeEach(() => {
  localStorage.clear();
  Object.values(mockApi).forEach((f) => f.mockReset());
  mockApi.getAppInfo.mockResolvedValue(info);
  mockApi.getConfig.mockResolvedValue(config);
  mockApi.currentProject.mockResolvedValue(projectView);
  mockApi.getSetup.mockResolvedValue(snap);
  mockApi.listCards.mockResolvedValue(demoCards());
  mockApi.queryCards.mockResolvedValue({ cards: demoCards(), total: demoCards().length });
  mockApi.listAssets.mockResolvedValue([]);
  mockApi.effectLibrary.mockResolvedValue(effectLibrary);
  mockApi.generatorDefaultRecipe.mockResolvedValue(recipe());
  mockApi.generatorRecipes.mockResolvedValue([]);
  mockApi.generatorBatches.mockResolvedValue([]);
  mockApi.logFrontendError.mockResolvedValue(undefined);
});

function go(path: string) {
  window.location.hash = path;
  return render(<App />);
}

describe("card generator", () => {
  it("is opened from the card library", async () => {
    const user = userEvent.setup();
    go("#/cards");
    await user.click(await screen.findByRole("link", { name: "Generate cards…" }));
    expect(await screen.findByRole("heading", { name: "Generate cards" })).toBeInTheDocument();
  });

  it("previews a batch, rerolls a card and creates the cards", async () => {
    const user = userEvent.setup();
    go("#/cards/generate");
    await screen.findByRole("heading", { name: "Generate cards" });
    mockApi.generatorPreview.mockResolvedValueOnce(preview([card("Ember Hound"), card("Cinder Imp", { flag: "under", spent: 3 })]));
    await user.click(await screen.findByRole("button", { name: "Preview cards" }));
    const grid = await screen.findByRole("list", { name: "Generated cards" });
    expect(within(grid).getAllByText("Ember Hound").length).toBeGreaterThan(0);
    expect(within(grid).getByText("Under budget")).toBeInTheDocument();
    expect(screen.getByLabelText("Batch summary")).toHaveTextContent("seed 42");
    expect(screen.getByText("Swift: no card took it")).toBeInTheDocument();
    expect(mockApi.generatorPreview).toHaveBeenCalledWith(expect.objectContaining({ count: 20 }), null);

    // Points per card.
    await user.click(within(grid).getAllByRole("button", { name: "Points" })[0]);
    expect(screen.getByLabelText("Ember Hound points")).toHaveTextContent("Attack 2: 2");

    // Reroll keeps the slot and avoids the other names.
    mockApi.generatorReroll.mockResolvedValueOnce(card("Ash Stalker"));
    await user.click(within(grid).getAllByRole("button", { name: "Reroll" })[1]);
    expect((await within(grid).findAllByText("Ash Stalker")).length).toBeGreaterThan(0);
    expect(mockApi.generatorReroll.mock.calls[0][3]).toEqual(["Ember Hound"]);

    mockApi.generatorCreate.mockResolvedValueOnce({ batchId: "b1", created: 2, skipped: [], cardIds: ["x", "y"] });
    await user.click(screen.getByRole("button", { name: "Create 2 cards" }));
    expect(await screen.findByText(/Created 2 cards/)).toBeInTheDocument();
    expect(mockApi.generatorCreate).toHaveBeenCalledWith("New recipe", 42, [expect.objectContaining({ name: "Ember Hound" }), expect.objectContaining({ name: "Ash Stalker" })]);
  });

  it("keeps locked cards when making the batch again, and leaves out cards with problems", async () => {
    const user = userEvent.setup();
    go("#/cards/generate");
    await screen.findByRole("heading", { name: "Generate cards" });
    mockApi.generatorPreview.mockResolvedValueOnce(preview([card("Keep Me"), card("Broken", { problems: ["Text is required"] })]));
    await user.click(await screen.findByRole("button", { name: "Preview cards" }));
    const grid = await screen.findByRole("list", { name: "Generated cards" });
    expect(within(grid).getByText(/Can't be created: Text is required/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Create 1 cards" })).toBeInTheDocument();
    await user.click(within(grid).getAllByRole("button", { name: "Lock" })[0]);
    mockApi.generatorPreview.mockResolvedValueOnce(preview([card("New One"), card("New Two")]));
    await user.click(screen.getByRole("button", { name: "Reroll all" }));
    await waitFor(() => expect(within(grid).getAllByText("New Two").length).toBeGreaterThan(0));
    expect(within(grid).getAllByText("Keep Me").length).toBeGreaterThan(0);
    expect(within(grid).queryAllByText("New One")).toHaveLength(0);
    // Reroll all asks for a new seed.
    expect(mockApi.generatorPreview.mock.calls[1][1]).toBeNull();
  });

  it("edits the recipe: power slider, rarity shares and a simple ability, then saves it", async () => {
    const user = userEvent.setup();
    go("#/cards/generate");
    await user.click(await screen.findByRole("tab", { name: "Power and rarity" }));
    fireEvent.change(screen.getByLabelText("Power"), { target: { value: "2" } });
    expect(screen.getByText("Stronger (+20%)")).toBeInTheDocument();
    await user.click(screen.getByRole("tab", { name: "Abilities" }));
    await user.selectOptions(screen.getByLabelText("Add a simple ability"), "draw");
    expect(screen.getByRole("table", { name: "Simple abilities" })).toHaveTextContent("Draw cards");
    mockApi.generatorSaveRecipe.mockImplementation(async (_id: string | null, r: Recipe) => ({ id: "r1", name: r.name, recipe: r, createdAt: "", updatedAt: "" }));
    await user.click(screen.getByRole("tab", { name: "Basics" }));
    const name = screen.getByLabelText("Recipe name");
    await user.clear(name);
    await user.type(name, "Fire commons");
    await user.click(screen.getByRole("checkbox", { name: /Mix when abilities happen/ }));
    await user.click(screen.getByRole("button", { name: "Save recipe" }));
    await screen.findByText('Saved the recipe "Fire commons".');
    const saved = mockApi.generatorSaveRecipe.mock.calls[0][1] as Recipe;
    expect(saved.name).toBe("Fire commons");
    expect(saved.power.slider).toBeGreaterThan(0);
    expect(saved.abilities.map((a) => a.pattern)).toEqual(["damage", "draw"]);
    expect(saved.variety).toEqual({ roles: true, triggers: false, targets: true, spread: true });
  });

  it("lists batches and undoes one into the trash", async () => {
    const user = userEvent.setup();
    mockApi.generatorBatches.mockResolvedValue([{ batchId: "b1", recipe: "Fire commons", createdAt: "2026-12-16T05:00:00Z", seed: 1, cards: 20, edited: 2 }]);
    mockApi.generatorUndoBatch.mockResolvedValue(20);
    go("#/cards/generate");
    const table = await screen.findByRole("region", { name: "Generated batches" });
    await user.click(await within(table).findByRole("button", { name: "Undo batch…" }));
    const dialog = screen.getByRole("dialog", { name: "Undo this generated batch?" });
    await user.click(within(dialog).getByLabelText(/Also move the 2 cards edited/));
    await user.click(within(dialog).getByRole("button", { name: "Move to trash" }));
    expect(mockApi.generatorUndoBatch).toHaveBeenCalledWith("b1", true);
    expect(await screen.findByText(/Moved 20 cards to the trash/)).toBeInTheDocument();
  });

  it("filters the library by batch and by needing an ability", async () => {
    const user = userEvent.setup();
    mockApi.generatorBatches.mockResolvedValue([{ batchId: "b1", recipe: "Fire commons", createdAt: "2026-12-16T05:00:00Z", seed: 1, cards: 20, edited: 0 }]);
    go("#/cards?batch=b1");
    await screen.findByRole("heading", { name: "Cards" });
    await waitFor(() => expect(mockApi.queryCards).toHaveBeenCalledWith(expect.objectContaining({ generatedBatch: "b1" })));
    await user.click(await screen.findByLabelText("Needs ability"));
    await waitFor(() => expect(mockApi.queryCards).toHaveBeenCalledWith(expect.objectContaining({ needsAbility: true })));
  });
});
