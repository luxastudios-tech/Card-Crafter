import { CARD_BACK_KEY } from "./api/types";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { DeckEntry, LimitedView, SetupSnapshot } from "./api/types";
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
  testLimitedStart: vi.fn(),
  testLimitedView: vi.fn(),
  testLimitedPick: vi.fn(),
  testLimitedSaveDeck: vi.fn(),
  startLimitedTestMatch: vi.fn(),
  tableMatchView: vi.fn(),
  savedTableMatch: vi.fn(),
  logFrontendError: vi.fn(),
}));
vi.mock("./api/client", async (orig) => {
  const actual = await orig<typeof import("./api/client")>();
  return { ...actual, api: mockApi };
});

import { App } from "./App";
import { LimitedScreen, type LimitedBackend } from "./limited/LimitedScreen";

const cards = demoCards();
const id = (n: string) => cards.find((c) => c.name === n)!.id;

function snapWithLimited(on = true): SetupSnapshot {
  const s = demoSnapshot();
  s.rules = {
    ...s.rules,
    deck: { ...s.rules.deck, leader: undefined },
    packs: {
      enabled: false,
      packs: [{ id: "p1", name: "Embers", cardsPerPack: 3, cards: cards.map((c) => c.id), look: { color: "#aa2200", color2: "#ff8800", textColor: "#ffffff", imageFit: "window", foil: true } }],
      ...(on
        ? {
            limited: {
              sealed: { enabled: true, packs: [{ packId: "p1", count: 2 }] },
              draft: { enabled: true, seats: 4, rounds: ["p1", "p1"] },
              deck: { minCards: 3, freeCards: [id("Stone Brute")] },
            },
          }
        : {}),
    },
  };
  return s;
}

const report = (deck: DeckEntry[], valid: boolean) => ({
  valid,
  size: deck.reduce((n, e) => n + e.count, 0),
  minSize: 3,
  maxSize: null,
  elements: [],
  rules: [],
  problems: valid ? [] : [{ kind: "tooFew" as const, message: "the deck has too few cards" }],
});

function view(partial: Partial<LimitedView>): LimitedView {
  const deck = partial.deck ?? [];
  return {
    mode: "sealed",
    pool: [],
    ready: true,
    deck,
    leaderId: null,
    freeCards: [id("Stone Brute")],
    rivals: [
      { index: 0, name: "Rival 1", cards: 6, elements: [] },
      { index: 1, name: "Rival 2", cards: 6, elements: [] },
    ],
    report: report(deck, deck.reduce((n, e) => n + e.count, 0) >= 3),
    startedAt: "2026-12-16T00:00:00Z",
    ...partial,
  };
}

beforeEach(() => {
  localStorage.clear();
  Object.values(mockApi).forEach((f) => f.mockReset());
  mockApi.getAppInfo.mockResolvedValue(info);
  mockApi.getConfig.mockResolvedValue(config);
  mockApi.currentProject.mockResolvedValue(projectView);
  mockApi.getSetup.mockResolvedValue(snapWithLimited());
  mockApi.listCards.mockResolvedValue(cards);
  mockApi.listAssets.mockResolvedValue([]);
  mockApi.listDecks.mockResolvedValue([]);
  mockApi.tableMatchView.mockResolvedValue(null);
  mockApi.savedTableMatch.mockResolvedValue(null);
  mockApi.logFrontendError.mockResolvedValue(undefined);
});

function go(path: string) {
  window.location.hash = path;
  return render(<App />);
}

describe("sealed and draft settings (Card packs)", () => {
  it("turns on sealed with a suggested pack and saves it with the pack rules", async () => {
    mockApi.getSetup.mockResolvedValue(snapWithLimited(false));
    mockApi.saveRules.mockImplementation(async (r) => r);
    const user = userEvent.setup();
    go("#/packs");
    await user.click(await screen.findByLabelText("Sealed: open packs and build a deck from them"));
    expect(screen.getByLabelText("Sealed pack 1")).toHaveValue("p1");
    expect(screen.getByText(/6 packs in all/)).toBeInTheDocument();
    await user.click(screen.getByLabelText("Draft: pick a card, pass the pack, against computer drafters"));
    expect(within(screen.getByRole("list", { name: "Draft rounds" })).getAllByRole("listitem")).toHaveLength(3);
    await user.click(screen.getByRole("button", { name: "Save changes" }));
    await waitFor(() => expect(mockApi.saveRules).toHaveBeenCalled());
    const saved = mockApi.saveRules.mock.calls[0][0];
    expect(saved.packs.limited).toEqual({
      sealed: { enabled: true, packs: [{ packId: "p1", count: 6 }] },
      draft: { enabled: true, seats: 8, rounds: ["p1", "p1", "p1"] },
    });
  });

  it("leaves rules untouched when sealed and draft are never turned on", async () => {
    mockApi.getSetup.mockResolvedValue(snapWithLimited(false));
    mockApi.saveRules.mockImplementation(async (r) => r);
    const user = userEvent.setup();
    go("#/packs");
    await user.click(await screen.findByRole("button", { name: "New pack" }));
    await user.click(screen.getByRole("button", { name: "Save changes" }));
    await waitFor(() => expect(mockApi.saveRules).toHaveBeenCalled());
    expect(mockApi.saveRules.mock.calls[0][0].packs.limited).toBeUndefined();
  });
});

describe("sealed and draft test (studio)", () => {
  it("drafts pick by pick with the engine, keeping the event on the screen", async () => {
    const pack1 = [id("Ember Scout"), id("Fireball"), id("Stone Brute")];
    mockApi.testLimitedStart.mockResolvedValue({
      event: { n: 1 },
      view: view({ mode: "draft", ready: false, draft: { round: 1, rounds: 2, pick: 1, packId: "p1", pack: pack1, passLeft: true, done: false } }),
    });
    mockApi.testLimitedPick.mockResolvedValue({
      event: { n: 2 },
      view: view({ mode: "draft", ready: false, pool: [id("Fireball")], draft: { round: 1, rounds: 2, pick: 2, packId: "p1", pack: [id("Ember Scout")], passLeft: true, done: false } }),
    });
    const user = userEvent.setup();
    go("#/limited-test");
    expect(await screen.findByRole("heading", { name: "Sealed & draft test" })).toBeInTheDocument();
    expect(screen.getByText(/Draft with 3 computer drafters: 2 rounds/)).toBeInTheDocument();
    // A refusal is shown in the engine's words.
    mockApi.testLimitedStart.mockRejectedValueOnce({ code: "refused", message: "a draft pack has no cards" });
    await user.click(screen.getByRole("button", { name: "Start a draft" }));
    expect(await screen.findByText("a draft pack has no cards")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Start a draft" }));
    expect(mockApi.testLimitedStart).toHaveBeenCalledWith("draft");
    expect(await screen.findByText("Draft: round 1 of 2, pick 1")).toBeInTheDocument();
    expect(within(screen.getByRole("list", { name: "Your pack" })).getAllByRole("listitem")).toHaveLength(3);
    await user.click(screen.getByRole("button", { name: "Pick Fireball" }));
    expect(mockApi.testLimitedPick).toHaveBeenCalledWith({ n: 1 }, id("Fireball"));
    expect(await screen.findByText("Draft: round 1 of 2, pick 2")).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Your picks (1)" })).toBeInTheDocument();
    expect(JSON.parse(localStorage.getItem("limited-test:" + projectView.summary.id)!)).toEqual({ n: 2 });
  });

  it("builds a deck and plays a rival in Game Studio", async () => {
    const pool = [id("Ember Scout"), id("Ember Scout"), id("Fireball")];
    localStorage.setItem("limited-test:" + projectView.summary.id, JSON.stringify({ n: 5 }));
    mockApi.testLimitedView.mockResolvedValue({ event: { n: 5 }, view: view({ pool }) });
    const built = [
      { cardId: id("Ember Scout"), count: 2 },
      { cardId: id("Fireball"), count: 1 },
    ];
    mockApi.testLimitedSaveDeck.mockImplementation(async (_e, cs: DeckEntry[], _l, auto: boolean) => ({ event: { n: 6 }, view: view({ pool, deck: auto ? built : cs }) }));
    mockApi.startLimitedTestMatch.mockResolvedValue({});
    const user = userEvent.setup();
    go("#/limited-test");
    expect(await screen.findByText("Sealed: build your deck")).toBeInTheDocument();
    expect(mockApi.testLimitedView).toHaveBeenCalledWith({ n: 5 });
    expect(screen.getByRole("button", { name: "Play Rival 1" })).toBeDisabled();

    // Adding a card from the pool keeps the deck with the event.
    await user.click(screen.getAllByRole("button", { name: "Add Ember Scout" })[0]);
    expect(mockApi.testLimitedSaveDeck).toHaveBeenLastCalledWith({ n: 5 }, [{ cardId: id("Ember Scout"), count: 1 }], null, false);
    // A free card can be added beyond the pool.
    await user.click(screen.getByRole("button", { name: "Add Stone Brute (free)" }));
    expect(mockApi.testLimitedSaveDeck).toHaveBeenLastCalledWith({ n: 6 }, [
      { cardId: id("Ember Scout"), count: 1 },
      { cardId: id("Stone Brute"), count: 1 },
    ], null, false);

    await user.click(screen.getByRole("button", { name: "Build it for me" }));
    expect(mockApi.testLimitedSaveDeck).toHaveBeenLastCalledWith({ n: 6 }, [], null, true);
    expect(await screen.findByText("Ready to play")).toBeInTheDocument();
    await user.selectOptions(screen.getByLabelText("Computer level"), "easy");
    await user.click(screen.getByRole("button", { name: "Play Rival 2" }));
    expect(mockApi.startLimitedTestMatch).toHaveBeenCalledWith({ n: 6 }, 1, "easy", "");
    await waitFor(() => expect(window.location.hash).toBe("#/game"));
  });

  it("explains how to turn the events on", async () => {
    mockApi.getSetup.mockResolvedValue(snapWithLimited(false));
    go("#/limited-test");
    expect(await screen.findByText(/no sealed or draft events yet/)).toBeInTheDocument();
  });
});

describe("the shared screen", () => {
  const backend = () => ({
    start: vi.fn<LimitedBackend["start"]>(),
    pick: vi.fn<LimitedBackend["pick"]>(),
    saveDeck: vi.fn<LimitedBackend["saveDeck"]>(),
    end: vi.fn<LimitedBackend["end"]>().mockResolvedValue(undefined),
    play: vi.fn<LimitedBackend["play"]>(),
  });

  it("takes a card out of the deck and ends the event after asking", async () => {
    const b = backend();
    const onView = vi.fn();
    const deck = [{ cardId: id("Fireball"), count: 2 }];
    b.saveDeck.mockResolvedValue(view({ pool: [id("Fireball"), id("Fireball")] }));
    const user = userEvent.setup();
    render(<LimitedScreen snap={snapWithLimited()} cards={cards} view={view({ pool: [id("Fireball"), id("Fireball")], deck })} backend={b} onView={onView} />);
    // Both copies are in the deck: none left in the pool.
    expect(within(screen.getByRole("list", { name: "Your pool" })).getByText("× 0")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Add another Fireball" })).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "Take out Fireball" }));
    expect(b.saveDeck).toHaveBeenCalledWith([{ cardId: id("Fireball"), count: 1 }], null, false);
    await user.click(screen.getByRole("button", { name: "End event" }));
    await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "End event" }));
    await waitFor(() => expect(b.end).toHaveBeenCalled());
    await waitFor(() => expect(onView).toHaveBeenLastCalledWith(null));
  });

  it("enlarges a pool card on hover, with its back side", async () => {
    const two = cards.map((c) => (c.name === "Fireball" ? { ...c, values: { ...c.values, [CARD_BACK_KEY]: { mode: "info", name: "Fireball lore", values: {} } } } : c));
    const user = userEvent.setup();
    render(<LimitedScreen snap={snapWithLimited()} cards={two} view={view({ pool: [id("Fireball")] })} backend={backend()} onView={vi.fn()} />);
    await user.hover(screen.getByRole("button", { name: "Add Fireball" }));
    expect(await screen.findByRole("img", { name: "Enlarged Fireball, both sides" }, { timeout: 2000 })).toBeInTheDocument();
    await user.unhover(screen.getByRole("button", { name: "Add Fireball" }));
    expect(screen.queryByRole("img", { name: /^Enlarged/ })).toBeNull();
  });
});
