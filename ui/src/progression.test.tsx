import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { CardPack, GameRules, PackRules, PackStatus, SetupSnapshot, TestCollection } from "./api/types";
import { cardRarity, simulateOpen } from "./packs/model";
import type { CraftAction, CraftOption, PlayerStats } from "./progression/types";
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
  testPackStatus: vi.fn(),
  testOpenPacks: vi.fn(),
  testCraft: vi.fn(),
  logFrontendError: vi.fn(),
}));
vi.mock("./api/client", async (orig) => ({ ...(await orig<typeof import("./api/client")>()), api: mockApi }));
const mockPlayer = vi.hoisted(() => ({ changes: vi.fn(), info: vi.fn(), terms: vi.fn(async () => null), current: vi.fn(), stats: vi.fn(), clearStats: vi.fn(), profile: vi.fn(), packStatus: vi.fn() }));
vi.mock("./player/api", () => ({ playerApi: mockPlayer, pickGameFile: vi.fn() }));

import { App } from "./App";
import { guaranteeText, suggestedValues, tidyCrafting, winRate } from "./progression/model";
import { PlayerApp } from "./player/PlayerApp";
import { presetFrontEnd } from "./frontend/model";

const cards = demoCards();
const id = (n: string) => cards.find((c) => c.name === n)!.id;
let stored: SetupSnapshot;
const rarities = demoSnapshot().rarities;
/** The demo rarity some card has, and a card of it. */
const rareCard = cards.find((c) => cardRarity(c, demoSnapshot()))!;
const rare = cardRarity(rareCard, demoSnapshot())!;
const others = cards.filter((c) => cardRarity(c, demoSnapshot()) !== rare).slice(0, 4);

const pack = (more: Partial<CardPack> = {}): CardPack => ({
  id: "p1",
  name: "Embers",
  cardsPerPack: 3,
  cards: [rareCard.id, ...others.map((c) => c.id)],
  look: { color: "#aa2200", color2: "#ff8800", textColor: "#ffffff", imageFit: "window", foil: true },
  ...more,
});

beforeEach(() => {
  localStorage.clear();
  for (const m of [mockApi, mockPlayer]) Object.values(m).forEach((f) => f.mockReset());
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

const go = (path: string) => {
  window.location.hash = path;
  return render(<App />);
};
const lastPacks = (): PackRules => (mockApi.saveRules.mock.calls.at(-1)![0] as GameRules).packs!;

describe("guaranteed pulls", () => {
  it("are added to a pack, explained and saved", async () => {
    const user = userEvent.setup();
    stored.rules = { ...stored.rules, packs: { enabled: true, packs: [pack()] } };
    go("#/packs");
    const box = await screen.findByRole("group", { name: "Guaranteed pulls" });
    await user.click(within(box).getByRole("button", { name: "Add a guarantee" }));
    const g = within(box).getByRole("group", { name: "Guarantee 1" });
    // Only the wanted rarity stays ticked.
    for (const r of rarities) {
      const c = within(g).getByRole("checkbox", { name: r.name });
      if ((c as HTMLInputElement).checked !== (r.id === rare)) await user.click(c);
    }
    fireEvent.change(within(g).getByRole("spinbutton", { name: /Within this many packs/ }), { target: { value: "10" } });
    const name = rarities.find((r) => r.id === rare)!.name;
    expect(within(g).getByText(`At least 1 ${name} card in one of every 10 packs.`)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Save changes" }));
    await waitFor(() => expect(mockApi.saveRules).toHaveBeenCalled());
    expect(lastPacks().packs![0].guarantees).toEqual([{ id: "g1", rarityIds: [rare], count: 1, every: 10 }]);

    // Removing the last one leaves no trace.
    await user.click(within(await screen.findByRole("group", { name: "Guaranteed pulls" })).getByRole("button", { name: "Remove guarantee 1" }));
    await user.click(screen.getByRole("button", { name: "Save changes" }));
    await waitFor(() => expect(mockApi.saveRules).toHaveBeenCalledTimes(2));
    expect(lastPacks()).toEqual({ enabled: true, packs: [pack()] });
  });

  it("hold in Try opening, also for a rarity that never comes up by itself", () => {
    const snap = demoSnapshot();
    const isRare = (c: string) => c === rareCard.id;
    const every = pack({ rarityWeights: { [rare]: 0 }, guarantees: [{ id: "g1", rarityIds: [rare], count: 1, every: 1 }] });
    const third = pack({ rarityWeights: { [rare]: 0 }, guarantees: [{ id: "g1", rarityIds: [rare], count: 1, every: 3 }] });
    for (let i = 0; i < 30; i++) {
      const out = simulateOpen(every, cards, snap);
      expect(out).toHaveLength(3);
      expect(out.filter(isRare)).toHaveLength(1);
    }
    const since = {};
    const hits = Array.from({ length: 6 }, () => simulateOpen(third, cards, snap, since).some(isRare));
    expect(hits).toEqual([false, false, true, false, false, true]);
  });

  it("read plainly to players", () => {
    const g = { id: "g1", rarityIds: [rare], count: 2, every: 5 };
    const name = rarities.find((r) => r.id === rare)!.name;
    expect(guaranteeText({ ...g, every: 1 }, rarities)).toBe(`At least 2 ${name} cards in every pack`);
    expect(guaranteeText(g, rarities, { packId: "p1", guaranteeId: "g1", since: 2, within: 3 })).toBe(`At least 2 ${name} cards within the next 3 packs`);
    expect(guaranteeText(g, rarities, { packId: "p1", guaranteeId: "g1", since: 4, within: 1 })).toBe(`At least 2 ${name} cards in the next pack`);
  });
});

describe("crafting", () => {
  it("is turned on with amounts per rarity, and off leaves the rules as they were", async () => {
    const user = userEvent.setup();
    stored.rules = { ...stored.rules, packs: { enabled: true } };
    go("#/packs");
    const box = await screen.findByRole("group", { name: "Crafting" });
    const toggle = within(box).getByRole("checkbox", { name: "Players can craft cards" });
    await user.click(toggle);
    const name = within(box).getByRole("textbox", { name: "Name of the material" });
    await user.clear(name);
    await user.type(name, "Shards");
    const first = rarities[0];
    await user.click(within(box).getByRole("checkbox", { name: `Make ${first.name}` }));
    await user.click(screen.getByRole("button", { name: "Save changes" }));
    await waitFor(() => expect(mockApi.saveRules).toHaveBeenCalled());
    const c = lastPacks().crafting!;
    expect(c).toMatchObject({ enabled: true, name: "Shards", foilPercent: 400, other: { gives: 5, costs: 40 } });
    expect(c.rarities![first.id]).toEqual({ gives: 5 });
    expect(Object.keys(c.rarities!)).toHaveLength(rarities.length);
  });

  it("drops untouched settings and suggests more for later rarities", () => {
    expect(tidyCrafting(undefined)).toBeUndefined();
    expect(tidyCrafting({ enabled: false, name: "Dust", foilPercent: 400, other: { gives: 5, costs: 40 }, rarities: {} })).toBeUndefined();
    const s = suggestedValues([{ id: "a" }, { id: "b" }, { id: "c" }, { id: "d" }, { id: "e" }]);
    expect(s.a).toEqual({ gives: 5, costs: 40 });
    expect(s.e.costs!).toBeGreaterThan(s.d.costs!);
    for (const v of Object.values(s)) expect(v.gives!).toBeLessThanOrEqual(v.costs!);
  });

  it("makes a card and breaks spares down in the pack test, and keeps the material", async () => {
    const user = userEvent.setup();
    const scout = id("Ember Scout");
    const brute = id("Stone Brute");
    stored.rules = {
      ...stored.rules,
      packs: { enabled: true, lockedCards: [scout, brute], packs: [pack({ guarantees: [{ id: "g1", rarityIds: [rare], count: 1, every: 5 }] })], crafting: { enabled: true, name: "Dust", foilPercent: 400, other: { gives: 5, costs: 40 } } },
    };
    const statusOf = (c: TestCollection): PackStatus => ({
      enabled: true,
      packsOpened: c.packsOpened,
      cards: cards.map((x) => ({ cardId: x.id, pulled: c.cards[x.id] ?? 0, allowed: [scout, brute].includes(x.id) && !c.cards[x.id] ? 0 : null })),
      guarantees: [{ packId: "p1", guaranteeId: "g1", since: c.guarantees?.p1?.g1 ?? 0, within: 5 - (c.guarantees?.p1?.g1 ?? 0) }],
      crafting: {
        name: "Dust",
        dust: c.dust ?? 0,
        cards: cards.map((x): CraftOption => ({ cardId: x.id, gives: 5, foilGives: 20, costs: 40, spare: Math.max(0, (c.cards[x.id] ?? 0) - 1), makeable: [scout, brute].includes(x.id) && !c.cards[x.id] })),
      },
    });
    localStorage.setItem(`pack-test:${projectView.summary.id}`, JSON.stringify({ cards: { [scout]: 9 }, packsOpened: 3, dust: 0, guarantees: { p1: { g1: 3 } } }));
    mockApi.testPackStatus.mockImplementation(async (c: TestCollection) => statusOf(c));
    mockApi.testCraft.mockImplementation(async (c: TestCollection, a: CraftAction) => {
      const next = structuredClone(c);
      let gained = 0;
      if (a.type === "allSpares") {
        gained = 40;
        next.cards[scout] = 1;
        next.dust = 40;
      } else if (a.type === "make") {
        next.cards[a.cardId] = 1;
        next.dust = 0;
      }
      return { gained, spent: 0, status: statusOf(next), collection: next };
    });
    go("#/pack-test");
    const name = rarities.find((r) => r.id === rare)!.name;
    expect(await screen.findByText(`At least 1 ${name} card within the next 2 packs`)).toBeInTheDocument();
    const craft = screen.getByRole("group", { name: "Crafting" });
    await user.click(within(craft).getByRole("button", { name: "Break down all spares for 40 Dust" }));
    const ask = screen.getByRole("dialog", { name: "Break down all spares" });
    expect(ask).toHaveTextContent("8 spare copies for 40 Dust");
    await user.click(within(ask).getByRole("button", { name: "Break down" }));
    expect(await within(craft).findByText("You got 40 Dust.")).toBeInTheDocument();
    await waitFor(() => expect(within(craft).getByRole("button", { name: "Break down all spares" })).toBeDisabled());

    await user.click(screen.getByRole("button", { name: "Can make" }));
    await user.click(screen.getByRole("button", { name: "Stone Brute (locked)" }));
    await user.click(within(screen.getByRole("group", { name: "Craft Stone Brute" })).getByRole("button", { name: "Make for 40 Dust" }));
    expect(await screen.findByText("You made Stone Brute.")).toBeInTheDocument();
    expect(mockApi.testCraft).toHaveBeenLastCalledWith(expect.objectContaining({ dust: 40, guarantees: { p1: { g1: 3 } } }), { type: "make", cardId: brute });
    expect(JSON.parse(localStorage.getItem(`pack-test:${projectView.summary.id}`)!).cards).toEqual({ [scout]: 1, [brute]: 1 });
    expect(mockApi.saveRules).not.toHaveBeenCalled();
  });

  it("is not shown in a game without it", async () => {
    stored.rules = { ...stored.rules, packs: { enabled: true, packs: [pack()] } };
    mockApi.testPackStatus.mockResolvedValue({ enabled: true, packsOpened: 0, cards: cards.map((c) => ({ cardId: c.id, pulled: 0, allowed: null })) });
    go("#/pack-test");
    expect(await screen.findByRole("list", { name: "Collection" })).toBeInTheDocument();
    expect(screen.queryByRole("group", { name: "Crafting" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Can make" })).not.toBeInTheDocument();
  });
});

describe("player statistics", () => {
  const record: PlayerStats = {
    total: { won: 3, lost: 1, drawn: 0 },
    first: { won: 2, lost: 0, drawn: 0 },
    second: { won: 1, lost: 1, drawn: 0 },
    streak: 2,
    bestStreak: 2,
    turns: 30,
    damage: 60,
    decks: { a: { name: "Fire rush", won: 3, lost: 0, drawn: 0 }, b: { name: "Slow stones", won: 0, lost: 1, drawn: 0 } },
    opponents: { r: { name: "Robin", won: 3, lost: 1, drawn: 0 } },
    cards: { [id("Ember Scout")]: { played: 7, matches: 4, won: 3 }, gone: { played: 99, matches: 9, won: 9 } },
    recent: [{ at: "2026-12-22T00:00:00Z", outcome: "won", deck: "Fire rush", opponent: "Robin", turns: 8 }],
  };
  const opened = { game: { id: "g", name: "Five Realms", version: "1.0.0", publisher: "Me", deckMode: "builder" }, summary: { id: "proj-1", name: "Five Realms" } };
  const empty: PlayerStats = { ...record, total: { won: 0, lost: 0, drawn: 0 }, decks: {}, opponents: {}, cards: {}, recent: [] };
  beforeEach(() => {
    mockPlayer.info.mockResolvedValue({ version: "1", dataDir: "", logDir: "", bundledGame: null });
    mockPlayer.changes.mockResolvedValue({ versions: [], unseen: false });
    mockPlayer.current.mockResolvedValue(opened);
    mockPlayer.profile.mockResolvedValue({ name: "Ada" });
    mockPlayer.stats.mockResolvedValue(record);
    mockPlayer.clearStats.mockResolvedValue(undefined);
  });

  it("opens from a designed front end, with wins by deck and opponent, and can be cleared", async () => {
    const user = userEvent.setup();
    const front = presetFrontEnd("classic", {}, { ...stored.rules, packs: { enabled: false } }, []);
    const menu = front.screens![0].blocks!.find((b) => b.kind === "menu")!;
    if (menu.kind === "menu") menu.items = [{ label: "My record", action: { type: "stats" } }];
    stored.rules = { ...stored.rules, packs: { enabled: false }, frontEnd: front };
    render(<PlayerApp />);
    await user.click(await screen.findByRole("button", { name: "My record" }));
    expect(await screen.findByRole("row", { name: "Fire rush 3 3 0 100%" })).toBeInTheDocument();
    expect(screen.getByRole("row", { name: "Slow stones 1 0 1 0%" })).toBeInTheDocument();
    expect(screen.getByRole("row", { name: "Robin 4 3 1 75%" })).toBeInTheDocument();
    const top = screen.getByRole("region", { name: "Cards you play most" });
    expect(within(top).getAllByRole("listitem")).toHaveLength(1);
    expect(top).toHaveTextContent("Played 7 times");
    mockPlayer.stats.mockResolvedValue(empty);
    await user.click(screen.getByRole("button", { name: "Clear my statistics" }));
    expect(mockPlayer.clearStats).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "Clear" }));
    expect(await screen.findByText(/No finished matches yet/)).toBeInTheDocument();
    expect(mockPlayer.clearStats).toHaveBeenCalledTimes(1);
  });

  it("win rates are whole percents, or a dash before the first match", () => {
    expect(winRate({ won: 1, lost: 2, drawn: 0 })).toBe("33%");
    expect(winRate({ won: 0, lost: 0, drawn: 0 })).toBe("–");
  });
});
