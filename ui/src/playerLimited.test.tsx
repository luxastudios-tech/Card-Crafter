import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { LimitedView, SetupSnapshot } from "./api/types";
import type { InstalledGame, OpenedGame } from "./player/api";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";

const mockPlayer = vi.hoisted(() => ({
  changes: vi.fn(),
  info: vi.fn(),
  terms: vi.fn(async () => null),
  current: vi.fn(),
  decks: vi.fn(),
  packStatus: vi.fn(),
  matchReward: vi.fn(),
  limitedEvent: vi.fn(),
  limitedStart: vi.fn(),
  limitedPick: vi.fn(),
  limitedSaveDeck: vi.fn(),
  limitedEnd: vi.fn(),
  startLimitedMatch: vi.fn(),
}));
vi.mock("./player/api", () => ({ playerApi: mockPlayer, pickGameFile: vi.fn() }));
const mockApi = vi.hoisted(() => ({ getSetup: vi.fn(), listCards: vi.fn(), checkDeck: vi.fn(), logFrontendError: vi.fn() }));
vi.mock("./api/client", async (orig) => {
  const actual = await orig<typeof import("./api/client")>();
  return { ...actual, api: mockApi };
});
vi.mock("./routes/GameTable", () => ({
  PlayTable: ({ header }: { header: React.ReactNode }) => (
    <div>
      {header}
      <p>The table</p>
    </div>
  ),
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

function snap(on = true): SetupSnapshot {
  const s = demoSnapshot();
  s.rules = {
    ...s.rules,
    deck: { ...s.rules.deck, leader: undefined },
    packs: {
      enabled: false,
      packs: [{ id: "p1", name: "Embers", cardsPerPack: 2, cards: [id("Ember Scout"), id("Fireball")], look: { color: "#aa2200", color2: "#ff8800", textColor: "#ffffff", imageFit: "window", foil: true } }],
      ...(on ? { limited: { sealed: { enabled: true, packs: [{ packId: "p1", count: 3 }] } } } : {}),
    },
  };
  return s;
}

const ready: LimitedView = {
  mode: "sealed",
  pool: [id("Fireball")],
  ready: true,
  deck: [{ cardId: id("Fireball"), count: 1 }],
  leaderId: null,
  freeCards: [],
  rivals: [{ index: 0, name: "Rival 1", cards: 6, elements: [] }],
  report: { valid: true, size: 1, minSize: 1, maxSize: null, elements: [], rules: [], problems: [] },
  startedAt: "2026-12-16T00:00:00Z",
};

beforeEach(() => {
  Object.values(mockPlayer).forEach((f) => f.mockReset());
  Object.values(mockApi).forEach((f) => f.mockReset());
  mockPlayer.info.mockResolvedValue({ version: "0.1.0", dataDir: "/d", logDir: "/l", bundledGame: null });
  mockPlayer.changes.mockResolvedValue({ versions: [], unseen: false });
  mockPlayer.current.mockResolvedValue(opened);
  mockPlayer.decks.mockResolvedValue([]);
  mockPlayer.limitedEvent.mockResolvedValue(null);
  mockApi.getSetup.mockResolvedValue(snap());
  mockApi.listCards.mockResolvedValue(cards);
  mockApi.logFrontendError.mockResolvedValue(undefined);
});

describe("Homebrew Player: sealed and draft", () => {
  it("has no Sealed & draft section when the game has no events", async () => {
    mockApi.getSetup.mockResolvedValue(snap(false));
    render(<PlayerApp />);
    expect(await screen.findByRole("button", { name: "Decks" })).toBeInTheDocument();
    await waitFor(() => expect(mockApi.getSetup).toHaveBeenCalled());
    expect(screen.queryByRole("button", { name: "Sealed & draft" })).not.toBeInTheDocument();
  });

  it("opens a sealed event and plays a rival at the table", async () => {
    mockPlayer.limitedStart.mockResolvedValue(ready);
    mockPlayer.startLimitedMatch.mockResolvedValue({});
    const user = userEvent.setup();
    render(<PlayerApp />);
    await user.click(await screen.findByRole("button", { name: "Sealed & draft" }));
    expect(await screen.findByText(/Open 3 packs \(3 × Embers\)/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Start a draft" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Open sealed packs" }));
    expect(mockPlayer.limitedStart).toHaveBeenCalledWith("sealed");
    expect(await screen.findByText("Ready to play")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Play Rival 1" }));
    expect(mockPlayer.startLimitedMatch).toHaveBeenCalledWith(0, "normal", "");
    expect(await screen.findByText("The table")).toBeInTheDocument();
  });

  it("picks up the stored event", async () => {
    mockPlayer.limitedEvent.mockResolvedValue(ready);
    const user = userEvent.setup();
    render(<PlayerApp />);
    await user.click(await screen.findByRole("button", { name: "Sealed & draft" }));
    expect(await screen.findByText("Sealed: build your deck")).toBeInTheDocument();
  });
});
