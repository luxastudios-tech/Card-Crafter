import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { GameRules, PackRules, SetupSnapshot } from "./api/types";
import { packOdds, simulateOpen } from "./packs/model";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";
import { config, info, projectView } from "./test/fixtures";

const mockApi = vi.hoisted(() => ({
  getAppInfo: vi.fn(),
  getConfig: vi.fn(),
  currentProject: vi.fn(),
  getSetup: vi.fn(),
  listCards: vi.fn(),
  listAssets: vi.fn(),
  listDecks: vi.fn(),
  saveRules: vi.fn(),
  getCard: vi.fn(),
  saveCard: vi.fn(),
  effectLibrary: vi.fn(),
  logFrontendError: vi.fn(),
}));
vi.mock("./api/client", async (orig) => {
  const actual = await orig<typeof import("./api/client")>();
  return { ...actual, api: mockApi };
});

import { App } from "./App";

const cards = demoCards();
const starter = { id: "0b5e8a52-1111-4c2e-9a00-000000000001", name: "Starter deck", description: "", isDemo: false, cards: [], createdAt: "", updatedAt: "" };
let stored: SetupSnapshot;

beforeEach(() => {
  localStorage.clear();
  Object.values(mockApi).forEach((f) => f.mockReset());
  stored = demoSnapshot();
  mockApi.getAppInfo.mockResolvedValue(info);
  mockApi.getConfig.mockResolvedValue(config);
  mockApi.currentProject.mockResolvedValue(projectView);
  mockApi.getSetup.mockImplementation(async () => structuredClone(stored));
  mockApi.listCards.mockResolvedValue(cards);
  mockApi.listAssets.mockResolvedValue([]);
  mockApi.listDecks.mockResolvedValue([starter]);
  mockApi.saveRules.mockImplementation(async (rules: GameRules) => {
    stored = { ...stored, rules };
    return rules;
  });
  mockApi.logFrontendError.mockResolvedValue(undefined);
});

function go(path: string) {
  window.location.hash = path;
  return render(<App />);
}

const lastPacks = (): PackRules => (mockApi.saveRules.mock.calls.at(-1)![0] as GameRules).packs!;

describe("card packs (studio)", () => {
  it("has its own tab, and its switch is the same setting as in Game setup", async () => {
    const user = userEvent.setup();
    const view = go("#/packs");
    expect(await screen.findByRole("heading", { name: "Card packs" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Card packs" })).toBeInTheDocument();
    const toggle = screen.getByRole("checkbox", { name: "Use card packs to unlock cards" });
    expect(toggle).not.toBeChecked();
    await user.click(toggle);
    await waitFor(() => expect(mockApi.saveRules).toHaveBeenCalled());
    expect(lastPacks()).toEqual({ enabled: true });
    // Everything else in the rules is kept.
    expect((mockApi.saveRules.mock.calls[0][0] as GameRules).zones).toEqual(demoSnapshot().rules.zones);
    expect(await screen.findByText(/Card packs are on/)).toBeInTheDocument();
    view.unmount();

    // Game setup shows the same switch, already on.
    go("#/setup");
    await user.click(await screen.findByRole("tab", { name: /Rules/ }));
    await user.click(screen.getByRole("button", { name: /Deck building/ }));
    const same = await screen.findByRole("checkbox", { name: "Use card packs to unlock cards" });
    expect(same).toBeChecked();
  });

  it("builds a pack, locks cards and saves them with the rules", async () => {
    const user = userEvent.setup();
    stored = { ...stored, rules: { ...stored.rules, packs: { enabled: true } } };
    go("#/packs");
    await user.click(await screen.findByRole("button", { name: "New pack" }));
    const name = screen.getByLabelText("Name");
    await user.clear(name);
    await user.type(name, "Embers");
    const inside = screen.getByRole("list", { name: "Cards in this pack" });
    await user.click(within(inside).getByRole("checkbox", { name: "Ember Scout in this pack" }));
    await user.click(within(inside).getByRole("checkbox", { name: "Fireball in this pack" }));
    await user.click(screen.getByLabelText("Campaign only"));
    // Every card is unlocked by default until unticked.
    const unlocks = screen.getByRole("list", { name: "Cards unlocked by default" });
    const scout = within(unlocks).getByRole("checkbox", { name: "Ember Scout unlocked by default" });
    expect(scout).toBeChecked();
    await user.click(scout);
    // A locked card in no pack is flagged.
    await user.click(within(unlocks).getByRole("checkbox", { name: "Tide Warden unlocked by default" }));
    expect(screen.getByText(/in no pack, so players can never get it/)).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Save changes" }));
    await waitFor(() => expect(mockApi.saveRules).toHaveBeenCalled());
    const saved = lastPacks();
    expect(saved.packs![0].campaignOnly).toBe(true);
    expect(saved.enabled).toBe(true);
    expect(saved.packs).toHaveLength(1);
    expect(saved.packs![0].name).toBe("Embers");
    const id = (n: string) => cards.find((c) => c.name === n)!.id;
    expect(saved.packs![0].cards).toEqual([id("Ember Scout"), id("Fireball")]);
    expect(new Set(saved.lockedCards)).toEqual(new Set([id("Ember Scout"), id("Tide Warden")]));
  });

  it("lets players earn packs by playing instead of opening them freely", async () => {
    const user = userEvent.setup();
    stored = { ...stored, rules: { ...stored.rules, packs: { enabled: true } } };
    go("#/packs");
    const how = await screen.findByLabelText("How players get packs");
    expect(how).toHaveValue("free");
    await user.selectOptions(how, "They earn pack points by playing matches");
    // Suggested numbers to start from.
    expect(screen.getByLabelText("Points a new player gets")).toHaveValue(3);
    const perLoss = screen.getByLabelText("Points per loss");
    await user.clear(perLoss);
    await user.type(perLoss, "1");
    await user.click(screen.getByRole("button", { name: "Save changes" }));
    await waitFor(() => expect(mockApi.saveRules).toHaveBeenCalled());
    expect(lastPacks().earning).toEqual({ enabled: true, startingPacks: 3, perWin: 1, perLoss: 1, minTurns: 3 });
  });

  it("previews opening a pack by dragging across it, without unlocking anything", async () => {
    const user = userEvent.setup();
    const scout = cards.find((c) => c.name === "Ember Scout")!.id;
    stored = {
      ...stored,
      rules: {
        ...stored.rules,
        packs: { enabled: true, packs: [{ id: "p1", name: "Embers", cardsPerPack: 3, cards: [scout], look: { color: "#aa2200", color2: "#ff8800", textColor: "#ffffff", imageFit: "window", foil: true } }] },
      },
    };
    go("#/packs");
    await user.click(await screen.findByRole("button", { name: "Try opening" }));
    const dialog = screen.getByRole("dialog", { name: "Try opening a pack" });
    const stage = within(dialog).getByLabelText("Drag across the top of the pack to open it");
    stage.getBoundingClientRect = () => ({ left: 0, top: 0, width: 200, height: 320, right: 200, bottom: 320, x: 0, y: 0, toJSON: () => ({}) });
    fireEvent.pointerDown(stage, { clientX: 10, pointerId: 1 });
    fireEvent.pointerMove(stage, { clientX: 60, pointerId: 1 });
    // Not far enough yet: still sealed.
    expect(within(dialog).queryByLabelText("Pack contents")).not.toBeInTheDocument();
    fireEvent.pointerMove(stage, { clientX: 170, pointerId: 1 });
    const contents = await within(dialog).findByLabelText("Pack contents", {}, { timeout: 3000 });
    const flips = within(contents).getAllByRole("button", { name: /Flip card/ });
    expect(flips).toHaveLength(3);
    await user.click(within(contents).getByRole("button", { name: "Reveal all" }));
    expect(within(contents).getByRole("button", { name: "Open more" })).toBeInTheDocument();
    await user.click(within(contents).getByRole("button", { name: "Done" }));
    expect(mockApi.saveRules).not.toHaveBeenCalled();

    // Several packs open together, shown pack by pack.
    await user.selectOptions(screen.getByLabelText("Packs to try"), "3");
    await user.click(screen.getByRole("button", { name: "Try opening" }));
    const d2 = screen.getByRole("dialog", { name: "Try opening a pack" });
    await user.click(within(d2).getByRole("button", { name: "Tear open all 3" }));
    const c2 = await within(d2).findByLabelText("Pack contents", {}, { timeout: 3000 });
    expect(within(c2).getAllByRole("button", { name: /Flip card/ })).toHaveLength(9);
    expect(within(c2).getByLabelText("Pack 3")).toBeInTheDocument();
  });

  it("sets opening effects and big reveals per pack", async () => {
    const user = userEvent.setup();
    stored = { ...stored, rules: { ...stored.rules, packs: { enabled: true } } };
    go("#/packs");
    await user.click(await screen.findByRole("button", { name: "New pack" }));
    const fx = screen.getByRole("checkbox", { name: /Opening effects/ });
    expect(fx).toBeChecked();
    const rare = stored.rarities.at(-1)!;
    await user.click(within(screen.getByRole("group", { name: "Big reveal for" })).getByRole("checkbox", { name: rare.name }));
    await user.click(screen.getByRole("button", { name: "Save changes" }));
    await waitFor(() => expect(mockApi.saveRules).toHaveBeenCalled());
    expect(lastPacks().packs![0].look.specialRarities).toEqual([rare.id]);
    expect(lastPacks().packs![0].look.effects).toBe(true);
  });

  it("designs foil kinds with a live preview and sets each pack's foil chance", async () => {
    const user = userEvent.setup();
    stored = { ...stored, rules: { ...stored.rules, packs: { enabled: true } } };
    go("#/packs");
    await user.click(await screen.findByRole("button", { name: "New pack" }));
    expect(screen.getByText(/Add foil kinds under Foils/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Add foil kind" }));
    expect(screen.getByLabelText("Foil preview").querySelector("[data-foil]")).not.toBeNull();
    await user.selectOptions(screen.getByLabelText("Foil pattern"), "sparkle");
    await user.click(screen.getByRole("button", { name: "Add foil kind" }));
    await user.selectOptions(screen.getByLabelText("Foil area"), "frame");
    const chance = screen.getByLabelText("Chance each card is a foil (%)");
    await user.clear(chance);
    await user.type(chance, "10");
    const group = screen.getByRole("group", { name: "Pack foils" });
    await user.click(within(group).getByRole("checkbox", { name: "Full-art foil" }));
    // The last kind stays: none ticked would mean every kind again.
    expect(within(group).getByRole("checkbox", { name: "Art foil" })).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "Save changes" }));
    await waitFor(() => expect(mockApi.saveRules).toHaveBeenCalled());
    const saved = lastPacks();
    expect(saved.foils!.map((f) => [f.area, f.look.pattern])).toEqual([
      ["art", "sparkle"],
      ["frame", "rainbow"],
    ]);
    expect(saved.packs![0].foilChance).toBe(10);
    expect(saved.packs![0].foilKinds).toEqual([saved.foils![0].id]);
  });
});

describe("card packs: pack points and the shop", () => {
  it("names the points, prices packs and sells premade decks", async () => {
    const user = userEvent.setup();
    stored = { ...stored, rules: { ...stored.rules, packs: { enabled: true } } };
    go("#/packs");
    await user.selectOptions(await screen.findByLabelText("How players get packs"), "They earn pack points by playing matches");
    await user.type(screen.getByLabelText("Name of the points"), "Tokens");
    await user.click(screen.getByRole("checkbox", { name: "Players have a shop" }));
    const name = screen.getByLabelText("Currency name");
    await user.clear(name);
    await user.type(name, "Gold");
    await user.type(screen.getByLabelText("Currency symbol"), "G");
    await user.click(screen.getByRole("checkbox", { name: "Sell Starter deck" }));
    const price = screen.getByLabelText("Price of Starter deck");
    await user.clear(price);
    await user.type(price, "250");
    await user.click(screen.getByRole("button", { name: "New pack" }));
    const cost = screen.getByRole("group", { name: "Pack cost" });
    fireEvent.change(within(cost).getByLabelText("Tokens per pack"), { target: { value: "3" } });
    await user.click(within(cost).getByRole("checkbox", { name: "Sold in the shop for Gold" }));
    const packPrice = within(cost).getByLabelText("Price in Gold");
    await user.clear(packPrice);
    await user.type(packPrice, "40");
    await user.click(screen.getByRole("button", { name: "Save changes" }));
    await waitFor(() => expect(mockApi.saveRules).toHaveBeenCalled());
    const saved = lastPacks();
    expect(saved.earning?.name).toBe("Tokens");
    expect(saved.shop).toEqual({ enabled: true, currency: { name: "Gold", icon: "G", starting: 0, perWin: 100, perLoss: 0, perMatch: 0, minTurns: 3 }, decks: [{ deckId: starter.id, price: 250 }] });
    expect(saved.packs![0].pointCost).toBe(3);
    expect(saved.packs![0].price).toBe(40);
  });

  it("shows the picture picked for the shop's currency", async () => {
    mockApi.listAssets.mockResolvedValue([{ id: "coin-1", kind: "icons", originalFilename: "coin.webp", mime: "image/webp" }]);
    const base = stored.rules.packs ?? { enabled: true };
    stored = { ...stored, rules: { ...stored.rules, packs: { ...base, enabled: true, shop: { enabled: true, currency: { name: "Gold", iconAssetId: "coin-1", starting: 0, perWin: 1, perLoss: 0, perMatch: 0, minTurns: 1 } } } } };
    go("#/packs");
    const picture = await screen.findByLabelText("Currency picture");
    expect(picture).toHaveDisplayValue("coin.webp");
    expect(screen.queryByText("(missing asset)")).not.toBeInTheDocument();
  });

  it("warns about a pack players can never get", async () => {
    const user = userEvent.setup();
    stored = { ...stored, rules: { ...stored.rules, packs: { enabled: true, earning: { enabled: true, startingPacks: 1, perWin: 1, perLoss: 0, minTurns: 0 } } } };
    go("#/packs");
    await user.click(await screen.findByRole("button", { name: "New pack" }));
    await user.click(within(screen.getByRole("group", { name: "Pack cost" })).getByRole("checkbox", { name: "Can be opened with pack points" }));
    expect(screen.getByText("Players have no way to get this pack.")).toBeInTheDocument();
  });
});

describe("card editor: unlocked by default", () => {
  it("is hidden while packs are off, and saves the card's lock with the rules", async () => {
    const user = userEvent.setup();
    const scout = cards.find((c) => c.name === "Ember Scout")!;
    mockApi.getCard.mockResolvedValue(scout);
    mockApi.saveCard.mockImplementation(async (c: typeof scout) => ({ ...scout, ...c, parked: {} }));
    const view = go(`#/cards/${scout.id}`);
    expect(await screen.findByDisplayValue("Ember Scout")).toBeInTheDocument();
    expect(screen.queryByRole("checkbox", { name: "Unlocked by default" })).toBeNull();
    view.unmount();

    stored = { ...stored, rules: { ...stored.rules, packs: { enabled: true } } };
    go(`#/cards/${scout.id}`);
    const box = await screen.findByRole("checkbox", { name: "Unlocked by default" });
    expect(box).toBeChecked();
    await user.click(box);
    await user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(mockApi.saveRules).toHaveBeenCalled());
    expect(lastPacks()).toEqual({ enabled: true, lockedCards: [scout.id] });
    expect(mockApi.saveCard).toHaveBeenCalled();
  });
});

describe("pack odds", () => {
  it("weighs cards by rarity and skips rarities weighted 0", () => {
    const snap = demoSnapshot();
    const [common, uncommon] = snap.rarities;
    const pick = (r: string) => cards.find((c) => snap.cardTypes.find((t) => t.id === c.cardTypeId)?.data.fields.some((f) => f.kind === "rarity" && c.values[f.id] === r))!;
    const a = pick(common.id);
    const b = pick(uncommon.id);
    const pack = { id: "p", name: "P", cardsPerPack: 4, cards: [a.id, b.id], rarityWeights: { [common.id]: 0, [uncommon.id]: 3 }, look: { color: "#000000", color2: "#000000", textColor: "#ffffff", imageFit: "window" as const, foil: false } };
    const odds = packOdds(pack, cards, snap);
    expect(odds.find((o) => o.cardId === a.id)!.chance).toBe(0);
    expect(odds.find((o) => o.cardId === b.id)!.chance).toBe(1);
    expect(simulateOpen(pack, cards, snap)).toEqual([b.id, b.id, b.id, b.id]);
    expect(simulateOpen({ ...pack, noDuplicates: true }, cards, snap)).toEqual([b.id]);
  });
});
