// Bonus codes and Unlock Packs: the editors on the Events page, and what
// players see.
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Deck, FrontEnd, GameRules, SetupSnapshot } from "./api/types";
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
  sampleProgress: vi.fn(),
  logFrontendError: vi.fn(),
}));
const mockPlayer = vi.hoisted(() => ({ progress: vi.fn(), redeemCode: vi.fn(), openUnlockPack: vi.fn() }));
vi.mock("./api/client", async (orig) => ({ ...(await orig<typeof import("./api/client")>()), api: mockApi }));
vi.mock("./player/api", async (orig) => ({ ...(await orig<typeof import("./player/api")>()), playerApi: mockPlayer }));

import { App } from "./App";
import { FrontEndShell } from "./frontend/FrontEndShell";
import { actionAvailable, mainMenu } from "./frontend/model";
import type { HubData, HubDriver } from "./hub/driver";
import { goodsOf } from "./hub/goods";
import { hasCodes, hasLive, tidyLive } from "./live/model";
import type { UnlockPack } from "./live/types";
import { chanceOdds, codeProblem, newCode, newUnlockPack, pretendOpen, pretendRedeem, randomCode, sampleUnlock } from "./live/unlocks";
import { PlayerLive } from "./player/PlayerLive";
import { rewardText, usesOf } from "./progression/goals";
import type { ProgressView } from "./progression/goalTypes";

const cards = demoCards();
const deck = { id: "d1", name: "Fire deck", cards: [{ cardId: cards[0].id, count: 4 }] } as unknown as Deck;
const chest: UnlockPack = { ...newUnlockPack(0), id: "chest", name: "Dragon chest", rewards: [{ type: "currency", currency: "gems", amount: 50 }], draws: 1, chances: [{ weight: 3, reward: { type: "title", title: "Wyrm" } }, { weight: 1, reward: { type: "deck", deckId: "d1", name: "Fire deck", coverCardId: cards[0].id } }] };
const game = (): GameRules => ({
  ...demoSnapshot().rules,
  progression: { currencies: [{ id: "gems", currency: { name: "Gems", starting: 0, perWin: 1, perLoss: 0, perMatch: 0, minTurns: 0 } }] },
  campaigns: { shops: [{ id: "s", name: "Stall", items: [{ id: "i", sells: { type: "unlockPack", packId: "chest", count: 1 }, price: { currency: "gems", amount: 80 } }] }] },
  live: { codes: [{ id: "c", code: "Dragon-2026", message: "Welcome!", rewards: [{ type: "unlockPack", packId: "chest", count: 2 }] }], unlockPacks: [chest] },
});
const progress = (more: Partial<ProgressView> = {}): ProgressView => ({ money: [{ id: "gems", name: "Gems", icon: "", amount: 100 }], looks: [], titles: [], packs: {}, achievements: [], daily: [], weekly: [], ...more });
let stored: SetupSnapshot;
const last = () => mockApi.saveRules.mock.calls.at(-1)![0] as GameRules;

beforeEach(() => {
  vi.clearAllMocks();
  localStorage.clear();
  stored = { ...demoSnapshot(), rules: game() };
  mockApi.getAppInfo.mockResolvedValue(info);
  mockApi.getConfig.mockResolvedValue(config);
  mockApi.currentProject.mockResolvedValue(projectView);
  mockApi.getSetup.mockImplementation(async () => structuredClone(stored));
  mockApi.listCards.mockResolvedValue(cards);
  mockApi.listAssets.mockResolvedValue([]);
  mockApi.listDecks.mockResolvedValue([deck]);
  mockApi.sampleProgress.mockImplementation(async () => progress());
  mockApi.saveRules.mockImplementation(async (rules: GameRules) => {
    stored = { ...stored, rules };
    return rules;
  });
  mockPlayer.progress.mockImplementation(async () => progress());
});

describe("codes and packs", () => {
  it("finds what is wrong with a code", () => {
    const c = { id: "a", code: "sun-rise" };
    expect(codeProblem([c], c)).toBeNull();
    expect(codeProblem([c, { id: "b", code: "SUN RISE" }], c)).toMatch(/same/);
    for (const code of ["ab", "a!bcd", "", "x".repeat(41)]) expect(codeProblem([], { id: "a", code })).toMatch(/3 to 40/);
    expect(codeProblem([], newCode())).toBeNull();
    expect(randomCode()).toMatch(/^[A-Z2-9]{4}-[A-Z2-9]{4}-[A-Z2-9]{4}$/);
  });

  it("works out how likely each thing is", () => {
    const of = (...w: number[]) => w.map((weight) => ({ weight, reward: { type: "title" as const, title: String(weight) } }));
    expect(chanceOdds(of(3, 1), 1)).toEqual([0.75, 0.25]);
    expect(chanceOdds(of(3, 1), 2)).toEqual([1, 1]);
    expect(chanceOdds(of(3, 1), 0)).toEqual([0, 0]);
    // Two of 2, 1, 1: 1/2 + 1/4*2/3 + 1/4*2/3, and the rest shared.
    const [a, b, c] = chanceOdds(of(2, 1, 1), 2);
    expect(a).toBeCloseTo(5 / 6, 2);
    expect(b).toBeCloseTo(7 / 12, 2);
    expect(c).toBeCloseTo(b, 6);
  });

  it("draws nothing twice", () => {
    for (let n = 0; n < 30; n++) {
      const got = sampleUnlock({ ...chest, draws: 5 });
      expect(got).toHaveLength(3);
      expect(new Set(got).size).toBe(3);
    }
  });

  it("lets the studio's pretend player use a code and open what it gave", () => {
    const rules = game();
    const r = pretendRedeem(rules, progress(), " dragon 2026 ");
    expect(r).toMatchObject({ message: "Welcome!", progress: { unlocks: { chest: 2 } } });
    expect(pretendOpen(rules, r.progress, "chest").progress.unlocks).toEqual({ chest: 1 });
    expect(() => pretendRedeem(rules, progress(), "nope")).toThrow(/does not work/);
    rules.live!.codes![0].off = true;
    expect(() => pretendRedeem(rules, progress(), "Dragon2026")).toThrow(/does not work/);
  });

  it("saves nothing that is not set", () => {
    expect(tidyLive({ codes: [], unlockPacks: [] })).toBeUndefined();
    expect(tidyLive({ codes: [{ id: "a", code: " X-1 ", message: " ", dates: {}, off: false, rewards: [] }] })).toEqual({ codes: [{ id: "a", code: "X-1" }] });
    const { rewards: _r, chances: _c, draws: _d, ...plain } = chest;
    expect(tidyLive({ unlockPacks: [{ ...chest, description: " ", rewards: [], chances: [], draws: 0 }] })).toEqual({ unlockPacks: [plain] });
  });

  it("is a part of the game like the others", () => {
    const rules = game();
    expect(hasLive(rules)).toBe(true);
    expect(actionAvailable({ type: "unlocks" }, { rules, scenarios: [] })).toBe(true);
    expect(mainMenu(rules).some((i) => i.action.type === "unlocks")).toBe(true);
    expect(hasCodes({ ...rules, live: { codes: [{ id: "a", code: "abc", off: true }] } })).toBe(false);
    expect(usesOf(rules, { unlockPack: "chest" })).toEqual(['the bonus code "Dragon-2026"', 'the shop "Stall"']);
    expect(rewardText(rules, { type: "unlockPack", packId: "chest", count: 2 }, () => undefined)).toBe("2 × Dragon chest");
    expect(rewardText(rules, { type: "deck", deckId: "d1", name: "Fire deck" }, () => undefined)).toBe("The deck Fire deck");
  });

  it("is for sale in the ready-drawn shop, and a deck only once", () => {
    const rules = game();
    rules.campaigns!.shops![0].items!.push({ id: "j", sells: { type: "deck", deckId: "d1", name: "Fire deck" }, price: { currency: "gems", amount: 5 } });
    const data = (decks: unknown[]) => ({ decks, progress: progress(), packs: null, shops: {} }) as unknown as HubData;
    const goods = goodsOf({ ...stored, rules }, data([]), () => undefined);
    expect(goods.map((g) => [g.name, g.shelf, g.state])).toEqual([
      ["Dragon chest", "packs", "sale"],
      ["Fire deck", "decks", "sale"],
    ]);
    expect(goods[0].art).toMatchObject({ type: "pack", pack: { name: "Dragon chest" } });
    expect(goodsOf({ ...stored, rules }, data([{ id: "d1" }]), () => undefined)[1].state).toBe("owned");
  });
});

describe("the Events page", () => {
  const open = async (tab: string) => {
    window.location.hash = "#/events";
    const user = userEvent.setup();
    render(<App />);
    await user.click(await screen.findByRole("button", { name: tab }));
    return user;
  };

  it("adds a bonus code that gives a deck", async () => {
    stored.rules.live = undefined;
    const user = await open("Bonus codes");
    await user.click(screen.getByRole("button", { name: "Add a bonus code" }));
    const code = screen.getByRole("textbox", { name: "Code" });
    expect(code).not.toHaveValue("");
    await user.clear(code);
    await user.type(code, "a!");
    expect(screen.getByText(/3 to 40 letters/)).toBeInTheDocument();
    await user.clear(code);
    await user.type(code, "SUNRISE");
    await user.type(screen.getByRole("textbox", { name: "What the player reads" }), "Good morning");
    await waitFor(() => expect(screen.getByRole("option", { name: "A deck" })).toBeEnabled());
    await user.selectOptions(screen.getByRole("combobox", { name: "Add a reward" }), "deck");
    await user.click(screen.getByRole("button", { name: "Save changes" }));
    await waitFor(() => expect(mockApi.saveRules).toHaveBeenCalled());
    expect(last().live!.codes).toEqual([{ id: expect.any(String), code: "SUNRISE", message: "Good morning", rewards: [{ type: "deck", deckId: "d1", name: "Fire deck", coverCardId: cards[0].id }] }]);
  });

  it("builds an Unlock Pack, tries it and sells it", async () => {
    stored.rules.live = undefined;
    stored.rules.campaigns!.shops![0].items = [];
    const user = await open("Unlock Packs");
    await user.click(screen.getByRole("button", { name: "Add an Unlock Pack" }));
    expect(screen.getByRole("button", { name: "Try opening it" })).toBeDisabled();
    await user.selectOptions(screen.getByRole("combobox", { name: "Add a reward" }), "currency");
    const may = screen.getByRole("combobox", { name: "Add something it may hold" });
    expect(within(may).queryByRole("option", { name: /Unlock Pack/ })).toBeNull();
    await user.selectOptions(may, "title");
    await user.selectOptions(may, "card");
    const chances = screen.getByRole("group", { name: "Chances" });
    const first = within(chances).getAllByRole("spinbutton", { name: "Chance" })[0];
    fireEvent.change(first, { target: { value: "30" } });
    expect(within(chances).getByText("in 75% of packs")).toBeInTheDocument();
    // Changing what it is keeps its chance.
    await user.type(within(chances).getByRole("textbox", { name: "Title" }), "s");
    expect(within(chances).getByText("in 75% of packs")).toBeInTheDocument();
    await user.click(screen.getByRole("checkbox", { name: "In Stall" }));
    await user.click(screen.getByRole("button", { name: "Try opening it" }));
    const dialog = screen.getByRole("dialog", { name: /Opening/ });
    await user.click(within(dialog).getByRole("button", { name: "Tear open" }));
    await user.click(await within(dialog).findByRole("button", { name: "Reveal all" }, { timeout: 5000 }));
    expect(within(dialog).getByText("50 Gems")).toBeInTheDocument();
    expect(within(dialog).getAllByRole("button", { name: /^Prize/ })).toHaveLength(2);
    await user.click(within(dialog).getByRole("button", { name: "Done" }));
    await user.click(screen.getByRole("button", { name: "Save changes" }));
    await waitFor(() => expect(mockApi.saveRules).toHaveBeenCalled());
    const pack = last().live!.unlockPacks![0];
    expect(pack).toMatchObject({ draws: 1, rewards: [{ type: "currency", currency: "gems", amount: 50 }], chances: [{ weight: 30, reward: { type: "title", title: "Champions" } }, { weight: 10, reward: { type: "card" } }] });
    expect(last().campaigns!.shops![0].items).toMatchObject([{ sells: { type: "unlockPack", packId: pack.id, count: 1 }, price: { currency: "gems", amount: 100 } }]);
  });

  it("does not delete a pack that something still gives", async () => {
    await open("Unlock Packs");
    const pack = screen.getByRole("region", { name: "Unlock Pack Dragon chest" });
    expect(within(pack).getByRole("button", { name: "Delete" })).toBeDisabled();
    expect(within(pack).getByText(/the bonus code "Dragon-2026", the shop "Stall"/)).toBeInTheDocument();
  });

  it("lets the creator try codes as a player", async () => {
    const user = await open("As a player");
    await user.type(await screen.findByRole("textbox", { name: "Enter a code" }), "dragon2026");
    await user.click(screen.getByRole("button", { name: "Use code" }));
    expect(await screen.findByText("Welcome!")).toBeInTheDocument();
    expect(screen.getByText("Dragon chest × 3")).toBeInTheDocument();
  });
});

describe("in the game", () => {
  it("redeems a code, says what went wrong and opens the pack", async () => {
    const user = userEvent.setup();
    const onChange = vi.fn();
    mockPlayer.redeemCode.mockRejectedValueOnce(new Error("you have used this code already"));
    mockPlayer.redeemCode.mockResolvedValueOnce({ message: "", rewards: [{ type: "unlockPack", packId: "chest", count: 1 }], progress: progress({ unlocks: { chest: 1 } }) });
    mockPlayer.openUnlockPack.mockResolvedValue({ packId: "chest", rewards: [{ type: "currency", currency: "gems", amount: 50 }, { type: "title", title: "Wyrm" }], progress: progress() });
    render(<PlayerLive page="unlocks" onChange={onChange} />);
    const box = await screen.findByRole("textbox", { name: "Enter a code" });
    expect(screen.getByText("You have no Unlock Packs right now.")).toBeInTheDocument();
    await user.type(box, "OLD{Enter}");
    expect(await screen.findByRole("alert")).toHaveTextContent("You have used this code already.");
    await user.clear(box);
    await user.type(box, " NEW {Enter}");
    expect(await screen.findByText("The code worked!")).toBeInTheDocument();
    expect(mockPlayer.redeemCode).toHaveBeenLastCalledWith("NEW");
    expect(screen.queryByRole("alert")).toBeNull();
    expect(onChange).toHaveBeenCalledTimes(1);

    const mine = screen.getByRole("list", { name: "Your Unlock Packs" });
    expect(within(mine).getByText("75%")).toBeInTheDocument();
    await user.click(within(mine).getByRole("button", { name: "Open Dragon chest" }));
    await user.click(screen.getByRole("button", { name: "Tear open" }));
    await user.click(await screen.findByRole("button", { name: "Reveal all" }, { timeout: 5000 }));
    // The pack is gone from the list, and what was in it still shows.
    expect(screen.getByText('The title "Wyrm"')).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Done" }));
    expect(screen.queryByRole("list", { name: "Your Unlock Packs" })).toBeNull();
    expect(onChange).toHaveBeenCalledTimes(2);
  });

  it("says before buying what can be in it", async () => {
    const user = userEvent.setup();
    const front: FrontEnd = { enabled: true, hub: { enabled: true } };
    const data = { decks: [], rivals: [], reports: {}, progress: progress(), packs: null, shops: {}, campaigns: [], runs: null, tournaments: null, stats: null, match: null } as unknown as HubData;
    const hub = { canBuild: true, load: vi.fn(async () => data), table: () => null, buyItem: vi.fn(async () => ({})) } as unknown as HubDriver;
    render(<FrontEndShell gameName="Game" gameKey="g" front={front} snap={{ ...stored, rules: { ...stored.rules, frontEnd: front } }} cards={cards} profile={null} ownership={null} saveProfile={async (p) => p} renderBuiltIn={() => null} hub={hub} />);
    await user.click(await screen.findByRole("button", { name: "Shop" }));
    await user.click(screen.getByRole("button", { name: /Dragon chest/ }));
    const ask = screen.getByRole("dialog", { name: "Buy Dragon chest" });
    expect(within(ask).getByText("What can be inside")).toBeInTheDocument();
    expect(within(ask).getByText("25%")).toBeInTheDocument();
    await user.click(within(ask).getByRole("button", { name: /^Buy for/ }));
    expect(hub.buyItem).toHaveBeenCalledWith("s", "i", false);
    expect(await screen.findByText(/Open it under Events/)).toBeInTheDocument();
  });

  it("stands under Events in the ready-drawn front end, marked while packs wait", async () => {
    const user = userEvent.setup();
    const front: FrontEnd = { enabled: true, hub: { enabled: true } };
    const data = { decks: [], rivals: [], reports: {}, progress: progress({ unlocks: { chest: 2 } }), packs: null, shops: {}, campaigns: [], runs: null, tournaments: null, stats: null, match: null } as unknown as HubData;
    const hub = { canBuild: true, load: vi.fn(async () => data), table: () => null, redeemCode: vi.fn(async () => ({ message: "Hi", rewards: [], progress: progress() })) } as unknown as HubDriver;
    render(<FrontEndShell gameName="Game" gameKey="g" front={front} snap={{ ...stored, rules: { ...stored.rules, frontEnd: front } }} cards={cards} profile={null} ownership={null} saveProfile={async (p) => p} renderBuiltIn={() => null} hub={hub} />);
    const tab = await screen.findByRole("button", { name: "Events" });
    expect(tab).toHaveClass("new");
    await user.click(tab);
    expect(screen.getByText("2 to open")).toBeInTheDocument();
    await user.type(screen.getByRole("textbox", { name: "Enter a code" }), "abc{Enter}");
    expect(await screen.findByText("Hi")).toBeInTheDocument();
    expect(vi.mocked(hub.load).mock.calls.length).toBeGreaterThan(1);
  });
});
