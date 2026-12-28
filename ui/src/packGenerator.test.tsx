import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Card, GameRules, PackFilter, PackRules, SetupSnapshot } from "./api/types";
import { filterText, fitsFilter } from "./packs/filter";
import { MAX_IDEAS, defaultRecipe, generatePacks } from "./packs/generate";
import { packCardIds } from "./packs/model";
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
  effectLibrary: vi.fn(),
  logFrontendError: vi.fn(),
}));
vi.mock("./api/client", async (orig) => {
  const actual = await orig<typeof import("./api/client")>();
  return { ...actual, api: mockApi };
});

import { App } from "./App";

const cards = demoCards();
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
  mockApi.listDecks.mockResolvedValue([]);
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
const element = (name: string) => demoSnapshot().elements.find((e) => e.name === name)!.id;

/** The same numbers every run. */
function seeded(seed: number) {
  let s = seed;
  return () => {
    s = (s * 16807) % 2147483647;
    return s / 2147483647;
  };
}

describe("pack filters", () => {
  const snap = demoSnapshot();
  const names = (f: PackFilter) => cards.filter((c) => fitsFilter(c, snap, f)).map((c) => c.name);

  it("needs a match in every list, by any of its entries", () => {
    expect(names({})).toHaveLength(cards.length);
    const fire = names({ elementIds: [element("Fire")] });
    expect(fire).toContain("Ember Scout");
    expect(fire).not.toContain("Tide Warden");
    expect(names({ elementIds: [element("Fire"), element("Water")] })).toEqual(expect.arrayContaining(["Ember Scout", "Tide Warden"]));
    expect(names({ tags: ["iMP"] })).toContain("Ember Scout");
    expect(names({ tags: ["Imp"], elementIds: [element("Water")] })).not.toContain("Ember Scout");
    expect(names({ elementIds: [element("Fire")], maxCost: 1 })).not.toContain("Spark Archer");
    const scout = cards.find((c) => c.name === "Ember Scout")!.id;
    expect(names({ tags: ["Imp"], exclude: [scout] })).not.toContain("Ember Scout");
  });

  it("can keep out cards that also have another element", () => {
    const scout = cards.find((c) => c.name === "Ember Scout")!;
    const hybrid: Card = { ...scout, id: "h", values: { ...scout.values, element: [element("Fire"), element("Water")] } };
    expect(fitsFilter(hybrid, snap, { elementIds: [element("Fire")] })).toBe(true);
    expect(fitsFilter(hybrid, snap, { elementIds: [element("Fire")], onlyElements: true })).toBe(false);
  });

  it("reads as words", () => {
    expect(filterText({}, snap)).toBe("Every card");
    const unit = snap.cardTypes.find((t) => t.name === "Unit")!.id;
    expect(filterText({ elementIds: [element("Fire"), element("Water")], cardTypeIds: [unit], tags: ["Imp"], minCost: 2 }, snap)).toBe("Fire or Water Unit cards tagged Imp, cost 2 or more");
  });
});

describe("pack generator", () => {
  const snap = demoSnapshot();
  const run = (patch = {}, avoid: { name: string; cardIds: string[] }[] = [], seed = 7) => generatePacks({ ...defaultRecipe(snap), ...patch }, cards, snap, new Set(), avoid, seeded(seed));

  it("makes as many different packs as asked for, each big enough", () => {
    for (let seed = 1; seed <= 20; seed++) {
      const { ideas, short } = run({ count: MAX_IDEAS }, [], seed);
      expect(ideas).toHaveLength(MAX_IDEAS);
      expect(short).toBe(false);
      expect(new Set(ideas.map((i) => i.pack.name)).size).toBe(MAX_IDEAS);
      expect(new Set(ideas.map((i) => [...i.cardIds].sort().join())).size).toBe(MAX_IDEAS);
      for (const i of ideas) {
        expect(i.cardIds.length).toBeGreaterThanOrEqual(8);
        // What the review shows is what the saved pack holds.
        expect(packCardIds(i.pack, cards, snap)).toEqual(i.cardIds);
      }
    }
  });

  it("does not repeat packs the game has, and says when it runs out", () => {
    const elements = { around: ["element"], mix: false, count: MAX_IDEAS, minCards: 1, cardsPerPack: 1 };
    const all = run(elements);
    expect(all.ideas).toHaveLength(snap.elements.length);
    expect(all.short).toBe(true);
    const fire = all.ideas.find((i) => i.theme === "Fire")!;
    const rest = run(elements, [{ name: fire.pack.name, cardIds: fire.cardIds }]);
    expect(rest.ideas.map((i) => i.theme)).not.toContain("Fire");
    expect(rest.ideas).toHaveLength(snap.elements.length - 1);
  });

  it("follows the choices: allowed cards, odds, promise, and a fixed list", () => {
    const rare = snap.rarities[2].id;
    const { ideas } = run({ only: { elementIds: [element("Fire"), element("Water")] }, growing: false, promise: true, price: 40 });
    expect(ideas.length).toBeGreaterThan(0);
    for (const { pack, cardIds } of ideas) {
      expect(pack.filter).toBeUndefined();
      expect(pack.cards).toEqual(cardIds);
      for (const id of cardIds) expect(fitsFilter(cards.find((c) => c.id === id)!, snap, { elementIds: [element("Fire"), element("Water")] })).toBe(true);
      expect(pack.rarityWeights![snap.rarities[0].id]).toBeGreaterThan(pack.rarityWeights![rare]);
      expect(pack.guarantees![0].rarityIds).not.toContain(snap.rarities[0].id);
      expect(pack.price).toBe(40);
    }
    expect(run({ odds: "even", promise: false }).ideas[0].pack).not.toHaveProperty("guarantees");
  });

  it("with nothing to build around makes one pack of the allowed cards", () => {
    const { ideas, short } = run({ around: [] });
    expect(ideas).toHaveLength(1);
    expect(ideas[0].cardIds).toHaveLength(cards.filter((c) => !c.values.$keptOut).length);
    expect(short).toBe(true);
  });

  it("offers three packs, and keeps only the ticked ones", async () => {
    const user = userEvent.setup();
    const before = { id: "p0", name: "Old pack", cardsPerPack: 5, cards: [], look: { color: "#000000", color2: "#000000", textColor: "#ffffff", imageFit: "window" as const, foil: true } };
    stored = { ...stored, rules: { ...stored.rules, packs: { enabled: true, packs: [before] } } };
    go("#/packs");
    await user.click(await screen.findByRole("link", { name: "Generate packs…" }));
    await user.click(await screen.findByRole("button", { name: "Make packs" }));
    const list = screen.getByRole("list", { name: "Pack ideas" });
    const ideas = () => within(list).getAllByRole("checkbox", { name: "Keep this pack" });
    expect(ideas()).toHaveLength(3);
    expect(mockApi.saveRules).not.toHaveBeenCalled();
    expect(screen.getByRole("button", { name: "Keep ticked (0)" })).toBeDisabled();

    // A ticked idea stays while the others are replaced.
    fireEvent.change(within(list).getAllByLabelText("Name")[1], { target: { value: "My favourite" } });
    await user.click(ideas()[1]);
    await user.click(screen.getByRole("button", { name: "Replace the unticked packs" }));
    expect(ideas()).toHaveLength(3);
    expect(within(list).getByDisplayValue("My favourite")).toBeInTheDocument();
    await user.click(ideas()[2]);
    await user.click(screen.getByRole("checkbox", { name: /Players must pull these cards/ }));
    await user.click(screen.getByRole("button", { name: "Keep ticked (2)" }));

    await waitFor(() => expect(mockApi.saveRules).toHaveBeenCalledTimes(1));
    const saved = lastPacks();
    expect(saved.packs).toHaveLength(3);
    expect(saved.packs![0]).toEqual(before);
    expect(saved.packs![1].name).toBe("My favourite");
    const inside = new Set(saved.packs!.slice(1).flatMap((p) => packCardIds(p, cards, snap)));
    expect(new Set(saved.lockedCards)).toEqual(inside);
    // The link opens the pack that was made.
    await user.click(await screen.findByRole("link", { name: "Open in Card packs" }));
    expect(await screen.findByRole("heading", { name: "My favourite" })).toBeInTheDocument();
  });

  it("can keep all, swap one, or remove all", async () => {
    const user = userEvent.setup();
    go("#/packs/generate");
    await user.click(await screen.findByRole("button", { name: "Make packs" }));
    const list = screen.getByRole("list", { name: "Pack ideas" });
    const names = () => within(list).getAllByLabelText("Name").map((x) => (x as HTMLInputElement).value);
    const was = names();
    await user.click(within(list).getAllByRole("button", { name: "Swap" })[0]);
    expect(names()[0]).not.toBe(was[0]);
    expect(names().slice(1)).toEqual(was.slice(1));

    await user.click(screen.getByRole("button", { name: "Remove all" }));
    expect(within(list).queryAllByRole("listitem")).toHaveLength(0);
    expect(mockApi.saveRules).not.toHaveBeenCalled();

    await user.click(screen.getByRole("button", { name: "Make packs" }));
    const kept = names();
    await user.click(screen.getByRole("button", { name: "Keep all" }));
    await waitFor(() => expect(mockApi.saveRules).toHaveBeenCalled());
    expect(lastPacks().packs!.map((p) => p.name)).toEqual(kept);
    expect(lastPacks().lockedCards).toBeUndefined();
  });
});

describe("filling a pack by filter (Card packs)", () => {
  it("picks elements and tags, leaves a card out, and can become a list", async () => {
    const user = userEvent.setup();
    stored = { ...stored, rules: { ...stored.rules, packs: { enabled: true } } };
    go("#/packs");
    await user.click(await screen.findByRole("button", { name: "New pack" }));
    await user.selectOptions(screen.getByLabelText("Pack contents"), "filter");
    const filter = screen.getByRole("group", { name: "Pack filter" });
    await user.click(within(within(filter).getByRole("group", { name: "Elements" })).getByRole("checkbox", { name: "Fire" }));
    await user.click(within(within(filter).getByRole("group", { name: "Tags" })).getByRole("checkbox", { name: "Imp" }));
    const inside = screen.getByRole("list", { name: "Cards in this pack" });
    const scout = within(inside).getByRole("checkbox", { name: "Ember Scout in this pack" });
    expect(scout).toBeChecked();
    expect(within(inside).getByRole("checkbox", { name: "Tide Warden in this pack" })).toBeDisabled();
    await user.click(scout);
    expect(scout).not.toBeChecked();
    expect(scout).toBeEnabled();

    await user.click(screen.getByRole("button", { name: "Save changes" }));
    await waitFor(() => expect(mockApi.saveRules).toHaveBeenCalled());
    const pack = lastPacks().packs![0];
    const scoutId = cards.find((c) => c.name === "Ember Scout")!.id;
    expect(pack.filter).toEqual({ elementIds: [element("Fire")], tags: ["Imp"], exclude: [scoutId] });

    const held = packCardIds(pack, cards, stored);
    expect(held.length).toBeGreaterThan(0);
    await user.click(screen.getByRole("button", { name: "Turn into a hand-picked list" }));
    await user.click(screen.getByRole("button", { name: "Save changes" }));
    await waitFor(() => expect(mockApi.saveRules).toHaveBeenCalledTimes(2));
    expect(lastPacks().packs![0].filter).toBeUndefined();
    expect(lastPacks().packs![0].cards).toEqual(held);
  });
});
