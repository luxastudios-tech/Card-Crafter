import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { SetupSnapshot } from "./api/types";
import type { InstalledGame, OpenedGame, PackStatus } from "./player/api";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";

const mockPlayer = vi.hoisted(() => ({
  changes: vi.fn(),
  info: vi.fn(),
  terms: vi.fn(async () => null),
  games: vi.fn(),
  checkFile: vi.fn(),
  install: vi.fn(),
  remove: vi.fn(),
  cover: vi.fn(),
  open: vi.fn(),
  current: vi.fn(),
  close: vi.fn(),
  decks: vi.fn(),
  saveDeck: vi.fn(),
  deleteDeck: vi.fn(),
  packStatus: vi.fn(),
  openPack: vi.fn(),
  buyDeck: vi.fn(),
}));
vi.mock("./player/api", () => ({ playerApi: mockPlayer, pickGameFile: vi.fn() }));
const mockApi = vi.hoisted(() => ({ getSetup: vi.fn(), listCards: vi.fn(), checkDeck: vi.fn(), logFrontendError: vi.fn() }));
vi.mock("./api/client", async (orig) => {
  const actual = await orig<typeof import("./api/client")>();
  return { ...actual, api: mockApi };
});
vi.mock("./routes/GameTable", () => ({
  PlayTable: ({ header }: { header: React.ReactNode }) => <div>{header}</div>,
}));

import { PlayerApp } from "./player/PlayerApp";

const cards = demoCards();
// The demo's Skeleton is made by abilities only: no collection counts it.
const shown = cards.filter((c) => !c.values.$keptOut);
const id = (n: string) => cards.find((c) => c.name === n)!.id;
const game: InstalledGame = {
  id: "me.five-realms",
  name: "Five Realms",
  version: "1.0.0",
  description: "",
  publisher: "Test Studio",
  publisherKey: "pk",
  fingerprint: "abcd",
  packageHash: "sha256:00",
  deckMode: "builder",
  premadeDecks: 0,
  cover: null,
  publishedAt: "2026-12-08T00:00:00Z",
  installedAt: "2026-12-08T00:00:00Z",
};
const opened: OpenedGame = { game, summary: { id: "proj-1", name: "Five Realms" } };

function snapWithPacks(enabled = true): SetupSnapshot {
  const s = demoSnapshot();
  s.rules = {
    ...s.rules,
    packs: {
      enabled,
      lockedCards: [id("Ember Scout"), id("Fireball")],
      packs: [{ id: "p1", name: "Embers", description: "Fire cards", cardsPerPack: 2, cards: [id("Ember Scout"), id("Fireball")], look: { color: "#aa2200", color2: "#ff8800", textColor: "#ffffff", imageFit: "window", foil: true } }],
    },
  };
  return s;
}

const statusOf = (pulled: Record<string, number>): PackStatus => ({
  enabled: true,
  packsOpened: Object.keys(pulled).length ? 1 : 0,
  cards: cards.map((c) => {
    const isLocked = c.id === id("Ember Scout") || c.id === id("Fireball");
    const n = pulled[c.id] ?? 0;
    return { cardId: c.id, pulled: n, allowed: isLocked && n === 0 ? 0 : null };
  }),
  packsToOpen: null,
  earning: { enabled: false, startingPacks: 0, perWin: 0, perLoss: 0, minTurns: 0 },
});

beforeEach(() => {
  Object.values(mockPlayer).forEach((f) => f.mockReset());
  Object.values(mockApi).forEach((f) => f.mockReset());
  mockPlayer.info.mockResolvedValue({ version: "0.1.0", dataDir: "/d", logDir: "/l", bundledGame: null });
  mockPlayer.changes.mockResolvedValue({ versions: [], unseen: false });
  mockPlayer.current.mockResolvedValue(opened);
  mockPlayer.decks.mockResolvedValue([]);
  mockPlayer.packStatus.mockResolvedValue(statusOf({}));
  mockApi.getSetup.mockResolvedValue(snapWithPacks());
  mockApi.listCards.mockResolvedValue(cards);
  mockApi.logFrontendError.mockResolvedValue(undefined);
});

describe("Homebrew Player: card packs", () => {
  it("has no Packs section when the game does not use packs", async () => {
    mockApi.getSetup.mockResolvedValue(snapWithPacks(false));
    render(<PlayerApp />);
    expect(await screen.findByRole("button", { name: "Decks" })).toBeInTheDocument();
    await waitFor(() => expect(mockApi.getSetup).toHaveBeenCalled());
    expect(screen.queryByRole("button", { name: "Open packs" })).not.toBeInTheDocument();
  });

  it("opens a pack by dragging, unlocks its cards and shows them as new", async () => {
    const user = userEvent.setup();
    render(<PlayerApp />);
    await user.click(await screen.findByRole("button", { name: "Open packs" }));
    expect(await screen.findByLabelText("Collection summary")).toHaveTextContent(`${shown.length - 2} of ${shown.length} cards unlocked`);
    expect(screen.getByRole("button", { name: "Ember Scout (locked)" })).toBeInTheDocument();

    const pulled = [
      { cardId: id("Ember Scout"), new: true, pulled: 1 },
      { cardId: id("Ember Scout"), new: false, pulled: 2 },
    ];
    mockPlayer.openPack.mockResolvedValue({ packId: "p1", cards: pulled, packs: [pulled], status: statusOf({ [id("Ember Scout")]: 2 }) });
    await user.click(screen.getByRole("button", { name: "Open Embers" }));
    const dialog = screen.getByRole("dialog", { name: "Opening Embers" });
    const stage = within(dialog).getByLabelText("Drag across the top of the pack to open it");
    stage.getBoundingClientRect = () => ({ left: 0, top: 0, width: 240, height: 380, right: 240, bottom: 380, x: 0, y: 0, toJSON: () => ({}) });
    fireEvent.pointerDown(stage, { clientX: 220, pointerId: 3 });
    fireEvent.pointerMove(stage, { clientX: 20, pointerId: 3 });
    await waitFor(() => expect(mockPlayer.openPack).toHaveBeenCalledWith("p1", 1, "points"));
    const contents = await within(dialog).findByLabelText("Pack contents", {}, { timeout: 3000 });
    await user.click(within(contents).getByRole("button", { name: "Flip card 1" }));
    expect(within(contents).getByText("New!")).toBeInTheDocument();
    await user.click(within(contents).getByRole("button", { name: "Done" }));
    expect(screen.getByLabelText("Collection summary")).toHaveTextContent(`${shown.length - 1} of ${shown.length} cards unlocked · 1 pack opened`);
    expect(screen.getByRole("button", { name: "Ember Scout" })).toBeInTheDocument();
  });

  it("opens up to 5 packs at once", async () => {
    const user = userEvent.setup();
    render(<PlayerApp />);
    await user.click(await screen.findByRole("button", { name: "Open packs" }));
    const pick = await screen.findByLabelText("How many Embers packs");
    expect(within(pick).getAllByRole("option")).toHaveLength(5);
    await user.selectOptions(pick, "5");
    const one = [{ cardId: id("Fireball"), new: false, pulled: 1 }];
    mockPlayer.openPack.mockResolvedValue({ packId: "p1", cards: [1, 2, 3, 4, 5].flatMap(() => one), packs: [1, 2, 3, 4, 5].map(() => one), status: statusOf({ [id("Fireball")]: 5 }) });
    await user.click(screen.getByRole("button", { name: "Open Embers" }));
    const dialog = screen.getByRole("dialog", { name: "Opening Embers" });
    expect(within(dialog).getByText("× 5")).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Tear open all 5" }));
    expect(mockPlayer.openPack).toHaveBeenCalledWith("p1", 5, "points");
    const contents = await within(dialog).findByLabelText("Pack contents", {}, { timeout: 3000 });
    expect(within(contents).getAllByRole("button", { name: /Flip card/ })).toHaveLength(5);
    expect(within(contents).getByLabelText("Pack 5")).toBeInTheDocument();
  });

  it("builds decks only from unlocked cards", async () => {
    const user = userEvent.setup();
    render(<PlayerApp />);
    await user.click(await screen.findByRole("button", { name: "Decks" }));
    await user.click(await screen.findByRole("button", { name: "New deck" }));
    expect(screen.getByText(/2 locked cards are not shown/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Add Ember Scout" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Add Tide Warden" })).toBeEnabled();
  });

  it("caps copies at what was pulled in copies mode", async () => {
    const user = userEvent.setup();
    const s = snapWithPacks();
    s.rules.packs!.collection = "copies";
    mockApi.getSetup.mockResolvedValue(s);
    const st = statusOf({});
    st.cards = st.cards.map((c) => (c.cardId === id("Ember Scout") ? { ...c, pulled: 1, allowed: 1 } : c));
    mockPlayer.packStatus.mockResolvedValue(st);
    render(<PlayerApp />);
    await user.click(await screen.findByRole("button", { name: "Decks" }));
    await user.click(await screen.findByRole("button", { name: "New deck" }));
    const add = await screen.findByRole("button", { name: "Add Ember Scout" });
    await user.click(add);
    expect(add).toBeDisabled();
    expect(screen.getByText("of 1")).toBeInTheDocument();
  });

  it("opens only earned packs when the game earns packs", async () => {
    const user = userEvent.setup();
    const earning = { enabled: true, startingPacks: 3, perWin: 2, perLoss: 1, minTurns: 3 };
    mockPlayer.packStatus.mockResolvedValue({ ...statusOf({}), packsToOpen: 2, earning });
    render(<PlayerApp />);
    await user.click(await screen.findByRole("button", { name: "Open packs" }));
    expect(await screen.findByLabelText("Earned packs")).toHaveTextContent("You have 2 packs to open. Play matches to earn more (2 per win, 1 per loss, from turn 3).");
    expect(within(screen.getByLabelText("How many Embers packs")).getAllByRole("option")).toHaveLength(2);
  });

  it("spends named pack points, buys packs with the shop's currency, and sells decks that open on screen", async () => {
    const user = userEvent.setup();
    const snap = snapWithPacks();
    const embers = snap.rules.packs!.packs![0];
    const tides = { ...embers, id: "p2", name: "Tides", pointCost: null, price: 40 };
    snap.rules.packs!.packs = [{ ...embers, pointCost: 2, price: 30 }, tides];
    snap.rules.packs!.earning = { enabled: true, startingPacks: 3, perWin: 2, perLoss: 0, minTurns: 3, name: "Tokens", icon: "T" };
    snap.rules.packs!.shop = { enabled: true, currency: { name: "Gold", icon: "", starting: 50, perWin: 30, perLoss: 0, perMatch: 0, minTurns: 3 } };
    mockApi.getSetup.mockResolvedValue(snap);
    const deck = { deckId: "d1", name: "Fire Starter", description: "Burn them down", price: 50, cardCount: 40, coverCardId: id("Fireball"), cardIds: [id("Fireball"), id("Ember Scout")], bought: false };
    const status = { ...statusOf({}), packsToOpen: 3, earning: snap.rules.packs!.earning, currency: 50, shopDecks: [deck] };
    mockPlayer.packStatus.mockResolvedValue(status);
    render(<PlayerApp />);
    await user.click(await screen.findByRole("button", { name: "Open packs" }));
    const bal = (await screen.findAllByLabelText("Your balances"))[0];
    expect(bal).toHaveTextContent("Tokens: 3 T");
    expect(bal).toHaveTextContent("Gold: 50");
    expect(screen.getByLabelText("Earned packs")).toHaveTextContent("You have 3 T.");
    // Embers costs 2 points (one at a time with 3) or 30 Gold; Tides only 40 Gold.
    expect(screen.getByRole("button", { name: "Open Embers" })).toHaveTextContent("Open pack (2 T)");
    expect(screen.getByRole("button", { name: "Buy Embers" })).toHaveTextContent("Buy for 30 Gold");
    expect(screen.queryByRole("button", { name: "Open Tides" })).toBeNull();
    const pulled = [{ cardId: id("Fireball"), new: true, pulled: 1 }];
    mockPlayer.openPack.mockResolvedValue({ packId: "p2", cards: pulled, packs: [pulled], status: { ...status, currency: 10 } });
    await user.click(screen.getByRole("button", { name: "Buy Tides" }));
    const dialog = screen.getByRole("dialog", { name: "Opening Tides" });
    const stage = within(dialog).getByLabelText("Drag across the top of the pack to open it");
    stage.getBoundingClientRect = () => ({ left: 0, top: 0, width: 240, height: 380, right: 240, bottom: 380, x: 0, y: 0, toJSON: () => ({}) });
    fireEvent.pointerDown(stage, { clientX: 220, pointerId: 3 });
    fireEvent.pointerMove(stage, { clientX: 20, pointerId: 3 });
    await waitFor(() => expect(mockPlayer.openPack).toHaveBeenCalledWith("p2", 1, "currency"));
    const contents = await within(dialog).findByLabelText("Pack contents", {}, { timeout: 3000 });
    await user.click(within(contents).getByRole("button", { name: "Done" }));
    // 10 Gold left: the deck can't be bought.
    const shop = screen.getByRole("list", { name: "Decks for sale" });
    expect(within(shop).getByRole("button", { name: "Buy Fire Starter" })).toBeDisabled();
  }, 15000);

  it("buys a deck and opens it card by card", async () => {
    const user = userEvent.setup();
    const snap = snapWithPacks();
    snap.rules.packs!.shop = { enabled: true, currency: { name: "Gold", icon: "", starting: 50, perWin: 30, perLoss: 0, perMatch: 0, minTurns: 3 } };
    mockApi.getSetup.mockResolvedValue(snap);
    const deck = { deckId: "d1", name: "Fire Starter", description: "", price: 50, cardCount: 40, coverCardId: id("Fireball"), cardIds: [id("Fireball"), id("Ember Scout")], bought: false };
    const status = { ...statusOf({}), currency: 60, shopDecks: [deck] };
    mockPlayer.packStatus.mockResolvedValue(status);
    mockPlayer.buyDeck.mockRejectedValueOnce({ code: "refused", message: "that deck is not for sale" });
    mockPlayer.buyDeck.mockResolvedValue({
      deckId: "d1",
      cards: [
        { cardId: id("Fireball"), new: true, pulled: 3 },
        { cardId: id("Ember Scout"), new: true, pulled: 2 },
      ],
      status: { ...statusOf({ [id("Fireball")]: 3, [id("Ember Scout")]: 2 }), currency: 10, shopDecks: [{ ...deck, bought: true }], boughtDecks: ["d1"] },
    });
    render(<PlayerApp />);
    await user.click(await screen.findByRole("button", { name: "Open packs" }));
    await user.click(await screen.findByRole("button", { name: "Buy Fire Starter" }));
    expect(await screen.findByText("that deck is not for sale")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Buy Fire Starter" }));
    expect(mockPlayer.buyDeck).toHaveBeenCalledWith("d1");
    const opening = await screen.findByRole("dialog", { name: "Opening Fire Starter" });
    expect(within(opening).getByRole("button", { name: "Done" })).toBeDisabled();
    await user.click(within(opening).getByRole("button", { name: "Open the deck box" }));
    const fan = within(opening).getByRole("list", { name: "Deck contents" });
    await user.click(fan);
    expect(within(opening).getAllByText("New")).toHaveLength(2);
    expect(within(opening).getByText(/2 different cards, 2 new to you/)).toBeInTheDocument();
    await user.click(within(opening).getByRole("button", { name: "Done" }));
    expect(screen.getByText("Owned")).toBeInTheDocument();
    expect(screen.getByLabelText("Collection summary")).toHaveTextContent(`${shown.length} of ${shown.length} cards unlocked`);
  });

  it("spins through the packs in a full-screen carousel", async () => {
    const user = userEvent.setup();
    const snap = snapWithPacks();
    const embers = snap.rules.packs!.packs![0];
    snap.rules.packs!.packs = [embers, { ...embers, id: "p2", name: "Tides" }, { ...embers, id: "p3", name: "Stones" }];
    mockApi.getSetup.mockResolvedValue(snap);
    render(<PlayerApp />);
    await user.click(await screen.findByRole("button", { name: "Open packs" }));
    await user.click(await screen.findByRole("button", { name: "Spin through packs" }));
    const ring = screen.getByRole("dialog", { name: "Choose a pack" });
    const front = () => within(ring).getByLabelText("Pack in front");
    expect(within(front()).getByRole("heading", { name: "Embers" })).toBeInTheDocument();
    await user.click(within(ring).getByRole("button", { name: "Next pack" }));
    expect(within(front()).getByRole("heading", { name: "Tides" })).toBeInTheDocument();
    fireEvent.keyDown(ring, { key: "ArrowLeft" });
    fireEvent.keyDown(ring, { key: "ArrowLeft" });
    expect(within(front()).getByRole("heading", { name: "Stones" })).toBeInTheDocument();
    await user.click(within(ring).getByRole("button", { name: "Show Embers" }));
    expect(within(front()).getByRole("heading", { name: "Embers" })).toBeInTheDocument();
    // Opening from the carousel uses the same pack opening.
    await user.click(within(front()).getByRole("button", { name: "Open Embers" }));
    expect(screen.getByRole("dialog", { name: "Opening Embers" })).toBeInTheDocument();
  });

  it("cannot open a pack with none earned", async () => {
    const user = userEvent.setup();
    const earning = { enabled: true, startingPacks: 0, perWin: 1, perLoss: 0, minTurns: 0 };
    mockPlayer.packStatus.mockResolvedValue({ ...statusOf({}), packsToOpen: 0, earning });
    render(<PlayerApp />);
    await user.click(await screen.findByRole("button", { name: "Open packs" }));
    expect(await screen.findByLabelText("Earned packs")).toHaveTextContent("You have no packs to open. Play matches to earn more (1 per win).");
    expect(screen.getByRole("button", { name: "Open Embers" })).toBeDisabled();
  });
});
