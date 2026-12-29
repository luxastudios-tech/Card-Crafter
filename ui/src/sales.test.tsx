// Selling for real money: prices, the shop editor's switch, the Sales page,
// and buying with a code in both kinds of shop.
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { FrontEnd, GameRules, SetupSnapshot } from "./api/types";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";
import { config, info, projectView } from "./test/fixtures";

const mockApi = vi.hoisted(() => Object.fromEntries(["getAppInfo", "getConfig", "currentProject", "getSetup", "listCards", "listAssets", "listDecks", "saveRules", "sampleProgress", "logFrontendError"].map((k) => [k, vi.fn()])));
const mockPlayer = vi.hoisted(() => Object.fromEntries(["progress", "redeemCode", "openUnlockPack", "store", "openStorePage", "askAboutPurchases", "singleShop", "packStatus", "liveShopOpens"].map((k) => [k, vi.fn()])));
const mockSales = vi.hoisted(() => Object.fromEntries(["view", "agree", "savePage", "openTokenPage", "setUp", "check", "backUp", "restore", "makeCodes", "writeCodes", "sales", "change"].map((k) => [k, vi.fn()])));
const files = vi.hoisted(() => ({ pickFile: vi.fn(), pickSaveFile: vi.fn() }));
vi.mock("./api/client", async (orig) => ({ ...(await orig<typeof import("./api/client")>()), api: mockApi }));
vi.mock("./player/api", async (orig) => ({ ...(await orig<typeof import("./player/api")>()), playerApi: mockPlayer }));
vi.mock("./sales/salesApi", () => ({ salesApi: mockSales }));
vi.mock("./sales/files", () => files);

import { App } from "./App";
import type { ShopItem } from "./campaigns/types";
import { FrontEndShell } from "./frontend/FrontEndShell";
import type { HubData, HubDriver } from "./hub/driver";
import { goodsOf } from "./hub/goods";
import { hasCodes } from "./live/model";
import { PlayerLive } from "./player/PlayerLive";
import { PlayerShop } from "./player/PlayerCampaigns";
import { UndoneSales } from "./player/UndoneSales";
import type { ProgressView } from "./progression/goalTypes";
import { digits, paidText, sellsForMoney } from "./sales/paid";
import type { SalesView, StoreView } from "./sales/types";

const cards = demoCards();
const gems: ShopItem = { id: "gems", name: "Bag of gems", sells: { type: "currency", currency: "gems", amount: 500 }, price: { amount: 0 }, paid: { amount: 499, currency: "USD" } };
const game = (): GameRules => ({
  ...demoSnapshot().rules,
  progression: { currencies: [{ id: "gems", currency: { name: "Gems", starting: 0, perWin: 1, perLoss: 0, perMatch: 0, minTurns: 0 } }] },
  campaigns: { shops: [{ id: "s", name: "Stall", items: [gems, { id: "t", sells: { type: "title", title: "Knight" }, price: { currency: "gems", amount: 80 } }] }] },
});
const progress = (more: Partial<ProgressView> = {}): ProgressView => ({ money: [{ id: "gems", name: "Gems", icon: "", amount: 100 }], looks: [], titles: [], packs: {}, achievements: [], daily: [], weekly: [], ...more });
const store = (more: Partial<StoreView> = {}): StoreView => ({ host: "store.example.dev", page: "https://www.example.com/buy", seller: "Moonlit Games", bought: [], ...more });
const got = { message: "Thank you for your purchase!", rewards: [gems.sells], progress: progress() };
let stored: SetupSnapshot;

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
  mockApi.listDecks.mockResolvedValue([]);
  mockApi.sampleProgress.mockResolvedValue(progress());
  mockApi.saveRules.mockImplementation(async (rules: GameRules) => (stored = { ...stored, rules }));
  mockPlayer.progress.mockResolvedValue(progress());
  mockPlayer.store.mockResolvedValue(store());
  mockPlayer.redeemCode.mockResolvedValue(got);
  mockPlayer.openStorePage.mockResolvedValue(undefined);
  mockPlayer.singleShop.mockResolvedValue({ bought: {}, money: progress().money, got: [] });
  mockPlayer.liveShopOpens.mockResolvedValue(false);
});

describe("prices in real money", () => {
  it("follow the currency's own digits", () => {
    expect([digits("USD"), digits("JPY"), digits("KWD")]).toEqual([2, 0, 3]);
    expect(paidText({ amount: 499, currency: "USD" }, "en-US")).toBe("$4.99");
    expect(paidText({ amount: 500, currency: "JPY" }, "en-US")).toBe("¥500");
    expect(paidText({ amount: 499, currency: "?" })).toBe("4.99 ?");
  });

  it("show in the shop, and the game has a place for codes", () => {
    const data = { progress: progress(), packs: null, shops: {} } as unknown as HubData;
    const good = goodsOf(stored, data, () => undefined).find((g) => g.name === "Bag of gems")!;
    expect(good).toMatchObject({ paid: gems.paid, state: "sale" });
    expect([sellsForMoney(stored.rules), hasCodes(stored.rules)]).toEqual([true, true]);
    const none = { ...stored.rules, campaigns: { shops: [{ id: "s", name: "Stall", campaign: "c", items: [gems] }] } };
    expect(hasCodes(none)).toBe(false);
  });
});

describe("the shop editor", () => {
  it("switches a thing to real money and back", async () => {
    stored.rules.campaigns!.shops![0].items = [{ ...gems, paid: undefined, limit: 2 }];
    window.location.hash = "#/shop";
    const user = userEvent.setup();
    render(<App />);
    const row = await screen.findByRole("listitem", { name: "Item 1" });
    await user.click(within(row).getByLabelText("Sell for real money"));
    expect(within(row).queryByLabelText("Limited")).toBeNull();
    const price = within(row).getByLabelText("Price");
    expect(price).toHaveValue("4.99");
    await user.clear(price);
    await user.type(price, "12.5");
    await user.selectOptions(within(row).getByLabelText("Price: currency"), "EUR");
    await user.click(screen.getByRole("button", { name: /^Save/ }));
    await waitFor(() => expect(mockApi.saveRules).toHaveBeenCalled());
    const saved = (mockApi.saveRules.mock.calls.at(-1)![0] as GameRules).campaigns!.shops![0].items![0];
    expect(saved).toMatchObject({ paid: { amount: 1250, currency: "EUR" }, price: { amount: 0 } });
    expect(saved.limit).toBeUndefined();
    await user.click(within(screen.getByRole("listitem", { name: "Item 1" })).getByLabelText("Sell for real money"));
    expect(within(screen.getByRole("listitem", { name: "Item 1" })).getByLabelText("Limited")).toBeInTheDocument();
  });
});

const sales = (more: Partial<SalesView> = {}): SalesView => ({
  terms: { title: "Selling with Homebrew", version: "1", text: "SELLING\n\n1. Who sells\n\nYou do.", textSha256: "hash", statements: ["I am an adult.", "I am the seller."], agreement: { version: "1", agreedAt: "2026-12-29T00:00:00Z" } as never, recordChanged: false },
  addon: true,
  store: { address: "https://store.example.dev/", key: "k", page: "" },
  keys: true,
  products: [{ id: "s/gems", shop: "Stall", item: gems, spends: true, chance: true }],
  ...more,
});
const openSales = async () => {
  window.location.hash = "#/sales";
  render(<App />);
  await screen.findByRole("heading", { name: "Sales", level: 1 });
  return userEvent.setup();
};

describe("the Sales page", () => {
  it("needs the addon", async () => {
    mockSales.view.mockResolvedValue(sales({ addon: false }));
    await openSales();
    expect(await screen.findByRole("link", { name: "Open Settings" })).toHaveAttribute("href", "#/settings");
    expect(screen.queryByText("Where players pay")).toBeNull();
  });

  it("asks once who the seller is, then sets up the store", async () => {
    const terms = { ...sales().terms, agreement: null };
    const empty = { address: "", key: "" };
    mockSales.view.mockResolvedValueOnce(sales({ terms, store: empty, keys: false })).mockResolvedValue(sales({ store: empty, keys: false }));
    mockSales.setUp.mockResolvedValueOnce({ accounts: [{ id: "a", name: "Me" }, { id: "b", name: "Work" }], answers: false, view: sales() }).mockResolvedValue({ answers: true, view: sales() });
    const user = await openSales();
    for (const box of await screen.findAllByRole("checkbox")) await user.click(box);
    await user.click(screen.getByRole("button", { name: "I agree" }));
    expect(mockSales.agree).toHaveBeenCalledWith("hash");
    await user.type(await screen.findByLabelText("Paste the token here"), "tok");
    await user.click(screen.getByRole("button", { name: "Set up my store" }));
    await user.selectOptions(await screen.findByLabelText("Which Cloudflare account?"), "Work");
    await user.click(screen.getByRole("button", { name: "Set up my store" }));
    expect(await screen.findByText(/Your store is online/)).toBeInTheDocument();
    expect(mockSales.setUp).toHaveBeenLastCalledWith("tok", "b", expect.any(Function));
    expect(screen.getByRole("button", { name: "Test the store" })).toBeInTheDocument();
  });

  it("makes codes, shows them once and saves them", async () => {
    mockSales.view.mockResolvedValue(sales());
    mockSales.makeCodes.mockResolvedValue(["HB.1", "HB.2"]);
    files.pickSaveFile.mockResolvedValue("/tmp/codes.txt");
    const user = await openSales();
    expect(await screen.findByText(/Some of this depends on chance/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Make codes for Bag of gems" }));
    const box = screen.getByRole("dialog");
    expect(within(box).getByLabelText("Computers each works on")).toHaveValue(1);
    await user.click(within(box).getByRole("button", { name: "Make codes" }));
    expect(await screen.findByLabelText("The new codes")).toHaveValue("HB.1\nHB.2");
    expect(mockSales.makeCodes).toHaveBeenCalledWith({ item: "s/gems", count: 10, computers: 1, note: "" });
    await user.click(screen.getByRole("button", { name: "Save as a file…" }));
    expect(mockSales.writeCodes).toHaveBeenCalledWith("/tmp/codes.txt", ["HB.1", "HB.2"]);
    await user.click(await screen.findByRole("button", { name: "Done" }));
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("finds a sale and cancels it", async () => {
    mockSales.view.mockResolvedValue(sales());
    mockSales.sales.mockResolvedValue({ sales: [{ id: "o1", hint: "PQRS", item: "s/gems", note: "Ana", computers: 1, used: 1, made: "2026-12-29T00:00:00Z", cancelled: null }], more: false });
    mockSales.change.mockResolvedValue(undefined);
    const user = await openSales();
    await user.click(await screen.findByRole("button", { name: "Show the newest" }));
    const row = (await screen.findByText("…PQRS")).closest("tr")!;
    expect(row).toHaveTextContent("Bag of gems");
    await user.click(within(row).getByRole("button", { name: "Cancel" }));
    await user.click(screen.getByRole("button", { name: "Cancel the sale" }));
    expect(mockSales.change).toHaveBeenCalledWith("o1", "cancel");
    expect(await screen.findByText(/The code no longer works/)).toBeInTheDocument();
  });

  it("says when this computer has no keys", async () => {
    mockSales.view.mockResolvedValue(sales({ keys: false }));
    await openSales();
    expect(await screen.findByText(/does not have the store's keys/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Make codes for Bag of gems" })).toBeDisabled();
  });
});

describe("a player", () => {
  const useCode = async (user: ReturnType<typeof userEvent.setup>, code: string) => {
    await user.type(await screen.findByLabelText("Enter the code"), code);
    await user.click(screen.getByRole("button", { name: "Use code" }));
  };

  it("buys with a code in a shop the creator designed", async () => {
    render(<PlayerShop shopId="s" gameName="Realms" />);
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: "Buy Bag of gems for $4.99" }));
    expect(await screen.findByText(/Sold by Moonlit Games, not by LUXA Studios/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Open the store page" }));
    expect(mockPlayer.openStorePage).toHaveBeenCalledWith("s/gems");
    mockPlayer.redeemCode.mockRejectedValueOnce(new Error("the store does not know this code. Check it for typing mistakes."));
    await useCode(user, "HB.X");
    expect(await screen.findByRole("alert")).toHaveTextContent(/^The store does not know this code. Check it for typing mistakes.$/);
    await user.click(screen.getByRole("button", { name: "Use code" }));
    expect(await screen.findByRole("status", { name: "What you got" })).toHaveTextContent("Thank you for your purchase!");
    // The game's own money was not touched.
    expect(mockPlayer.singleShop.mock.calls.every((c: unknown[]) => c[1] === null)).toBe(true);
  });

  it("buys with a code in the ready-drawn front end", async () => {
    const no = vi.fn();
    const data = { decks: [], rivals: [], reports: {}, progress: progress(), packs: null, shops: {}, campaigns: [], runs: null, tournaments: null, stats: null, match: null } as unknown as HubData;
    const driver = { canBuild: true, load: async () => data, table: () => null, redeemCode: mockPlayer.redeemCode, store: mockPlayer.store, openStorePage: mockPlayer.openStorePage, openLink: no } as unknown as HubDriver;
    const front = { enabled: true, hub: { enabled: true } } as unknown as FrontEnd;
    render(<FrontEndShell front={front} snap={{ ...stored, rules: { ...stored.rules, frontEnd: front } }} cards={cards} gameName="Realms" gameKey="g" profile={{ name: "Ana" } as never} saveProfile={async (p) => p} ownership={null} hub={driver} onQuit={no} renderBuiltIn={() => null} />);
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: /^Shop/ }));
    await user.click((await screen.findAllByRole("button", { name: /Bag of gems/ }))[0]);
    const box = await screen.findByRole("dialog", { name: "Buy Bag of gems" });
    expect(box).toHaveTextContent("$4.99");
    expect(within(box).queryByText("You have")).toBeNull();
    await useCode(user, "HB.ABCD-EFGH-JKMN-PQRS");
    expect(mockPlayer.redeemCode).toHaveBeenCalledWith("HB.ABCD-EFGH-JKMN-PQRS");
    expect(await within(box).findByText("Thank you for your purchase!")).toBeInTheDocument();
  });

  it("sees what was bought beside the box for codes", async () => {
    mockPlayer.store.mockResolvedValue(store({ bought: [{ order: "a", item: "s/gems", at: "2026-12-29T00:00:00Z", cancelled: false }, { order: "b", item: "s/old", at: "2026-12-29T00:00:00Z", cancelled: true }] }));
    render(<PlayerLive page="unlocks" />);
    const list = await screen.findByRole("region", { name: "Your purchases" });
    expect(list).toHaveTextContent("Bag of gems");
    expect(list).toHaveTextContent(/no longer sells.*cancelled by the seller/);
  });

  it("is told when a purchase was undone, and nothing when offline", async () => {
    mockPlayer.askAboutPurchases.mockRejectedValueOnce(new Error("offline"));
    const map = new Map(cards.map((c) => [c.id, c]));
    const first = render(<UndoneSales snap={stored} cards={map} />);
    await waitFor(() => expect(mockPlayer.askAboutPurchases).toHaveBeenCalled());
    expect(screen.queryByRole("dialog")).toBeNull();
    first.unmount();
    mockPlayer.askAboutPurchases.mockResolvedValue([{ order: "a", item: "s/gems", at: "", cancelled: true }]);
    const changed = vi.fn();
    render(<UndoneSales snap={stored} cards={map} onChange={changed} />);
    expect(await screen.findByRole("dialog", { name: "A purchase was cancelled" })).toHaveTextContent("Bag of gems");
    expect(changed).toHaveBeenCalled();
  });
});
