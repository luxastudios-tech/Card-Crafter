import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { SetupSnapshot } from "./api/types";
import type { InstalledGame, OpenedGame, PackStatus } from "./player/api";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";

const mockPlayer = vi.hoisted(() => ({
  info: vi.fn(),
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
  mockPlayer.current.mockResolvedValue(opened);
  mockPlayer.decks.mockResolvedValue([]);
  mockPlayer.packStatus.mockResolvedValue(statusOf({}));
  mockApi.getSetup.mockResolvedValue(snapWithPacks());
  mockApi.listCards.mockResolvedValue(cards);
  mockApi.logFrontendError.mockResolvedValue(undefined);
});

describe("CardForge Player: card packs", () => {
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
    expect(await screen.findByLabelText("Collection summary")).toHaveTextContent(`${cards.length - 2} of ${cards.length} cards unlocked`);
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
    await waitFor(() => expect(mockPlayer.openPack).toHaveBeenCalledWith("p1", 1));
    const contents = await within(dialog).findByLabelText("Pack contents", {}, { timeout: 3000 });
    await user.click(within(contents).getByRole("button", { name: "Flip card 1" }));
    expect(within(contents).getByText("New!")).toBeInTheDocument();
    await user.click(within(contents).getByRole("button", { name: "Done" }));
    expect(screen.getByLabelText("Collection summary")).toHaveTextContent(`${cards.length - 1} of ${cards.length} cards unlocked · 1 pack opened`);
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
    expect(mockPlayer.openPack).toHaveBeenCalledWith("p1", 5);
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
