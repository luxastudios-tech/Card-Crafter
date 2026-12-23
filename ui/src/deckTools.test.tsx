// Deck Builder tools: sample hands, decks as text, versions, the deck
// picture and the collection's extra filters.
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import demoDecks from "../../crates/cardforge-core/demo/decks.json";
import type { Card, Deck } from "./api/types";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";
import { config, info, projectView } from "./test/fixtures";

const mockApi = vi.hoisted(() => Object.fromEntries(["getAppInfo", "getConfig", "currentProject", "getSetup", "listCards", "listDecks", "checkDeck", "checkDeckCards", "saveDeck", "logFrontendError"].map((k) => [k, vi.fn()])));
const mockStudio = vi.hoisted(() => ({ finishDeck: vi.fn(), deckVersions: vi.fn(), noteDeckVersion: vi.fn(), restoreDeckVersion: vi.fn() }));
vi.mock("./api/client", async (orig) => ({ ...(await orig<typeof import("./api/client")>()), api: mockApi }));
vi.mock("./studio/api", () => ({ studioApi: mockStudio }));
vi.mock("./api/dialogs", () => ({ dialogs: {} }));

import { App } from "./App";
import { compareDecks } from "./decks/DeckVersionsDialog";
import { addCards } from "./decks/FinishDeckDialog";
import { pictureCards, pictureGrid } from "./decks/deckPicture";
import { deckToText, readDeckText } from "./decks/deckText";
import { NO_COLLECTION_FILTERS, passes } from "./decks/filters";
import { chanceOf, deal, dealRules, keep, nextTurn, openingHandSize, putOnBottom, seenBy, type DealRules } from "./decks/sampleHand";

const snap = demoSnapshot();
const cards = demoCards();
const byId = new Map(cards.map((c) => [c.id, c]));
const named = (n: string) => cards.find((c) => c.name === n)!;
const typeOf = (c: Card) => snap.cardTypes.find((t) => t.id === c.cardTypeId);
const decks: Deck[] = demoDecks.map((d) => ({ ...d, isDemo: true, createdAt: "", updatedAt: "" }));

describe("a deck as text", () => {
  it("reads the usual ways of writing a list", () => {
    const text = ["Units (5):", "3 Ember Scout", "2x fireball", "- Ember Scout x1", "Tide Warden", "// a comment", "# heading", "", "4 No Such Card"].join("\r\n");
    const r = readDeckText(text, cards);
    expect(r.cards).toEqual([
      { cardId: named("Ember Scout").id, count: 4 },
      { cardId: named("Fireball").id, count: 2 },
      { cardId: named("Tide Warden").id, count: 1 },
    ]);
    expect(r.unknown).toEqual(["4 No Such Card"]);
  });

  it("finds cards whose own name looks like a count, and typed quotes and dashes", () => {
    const c = (id: string, name: string) => ({ ...cards[0], id, name });
    const list = [c("a", "7 Seas"), c("b", "Unit x3"), c("d", "Dragon's Breath"), c("e", "Dragon’s breath"), c("f", "Commander: Reborn")];
    const r = readDeckText("7 Seas\n2 7 Seas\nUnit x3\n2 dragon’s breath\nCommander: Reborn", list);
    expect(r.cards).toEqual([
      { cardId: "a", count: 3 },
      { cardId: "b", count: 1 },
      { cardId: "d", count: 2 },
      { cardId: "f", count: 1 },
    ]);
    expect(r.unsure).toEqual(["Dragon's Breath"]);
  });

  it("reads back exactly what it wrote", () => {
    const d = decks[0];
    const leader = named("Tide Warden");
    const r = readDeckText(deckToText({ cards: d.cards, leaderId: leader.id }, byId, snap, "Hero"), cards, "Hero");
    const sort = (l: { cardId: string }[]) => [...l].sort((a, b) => a.cardId.localeCompare(b.cardId));
    expect(sort(r.cards)).toEqual(sort(d.cards));
    expect(r.leaderId).toBe(leader.id);
    expect(r.unknown).toEqual([]);
  });
});

describe("sample hands", () => {
  const rules: DealRules = { hand: 5, drawPerTurn: 1, firstTurnDraw: false, laterCards: 1, mulligans: 2, fewerEachTime: 1, freeFirst: true, bottom: false, setAside: 0 };
  const pile = Array.from({ length: 20 }, (_, i) => `c${i}`);

  it("follows the game's hand size, mulligans and draws", () => {
    expect([0, 1, 2].map((m) => openingHandSize(rules, true, m))).toEqual([5, 5, 4]);
    expect(openingHandSize(rules, false, 0)).toBe(6);
    let s = keep(deal(pile, rules, true), rules);
    expect([s.hand.length, s.deck.length]).toEqual([5, 15]);
    s = nextTurn(s, rules);
    expect(s.hand).toHaveLength(5);
    s = nextTurn(s, rules);
    expect([s.hand.length, s.deck.length]).toEqual([6, 14]);
    expect(new Set([...s.hand, ...s.deck]).size).toBe(20);
  });

  it("puts one card on the bottom for each bottom-style mulligan, and sets opening cards aside", () => {
    const r = { ...rules, bottom: true, fewerEachTime: 0, setAside: 3 };
    let s = keep(deal(pile, r, true, 2), r);
    expect([s.toBottom, s.kept]).toEqual([2, false]);
    const gone = s.hand[0];
    s = putOnBottom(putOnBottom(s, 0, r), 0, r);
    expect([s.hand.length, s.kept, s.deck.length]).toEqual([3, true, 14]);
    expect(s.deck.at(-2)).toBe(gone);
  });

  it("works out the odds", () => {
    expect(chanceOf(40, 4, 5)).toBeCloseTo(1 - 376992 / 658008, 6);
    expect(chanceOf(10, 1, 10)).toBe(1);
    expect(chanceOf(10, 0, 5)).toBe(0);
    expect([seenBy(0, true, rules), seenBy(1, true, rules), seenBy(3, true, rules), seenBy(1, false, rules)]).toEqual([5, 5, 7, 7]);
  });

  it("uses the leader's own hand size only when the game has leader stats", () => {
    const leader = { ...cards[0], values: { $leader: { startingHand: 9 } } };
    expect(dealRules(snap.rules, leader).hand).toBe(snap.rules.setup.startingHand);
    const withStats = { ...snap.rules, deck: { ...snap.rules.deck, leader: { label: "Hero", leaderStats: true } } } as typeof snap.rules;
    expect(dealRules(withStats, leader).hand).toBe(9);
  });
});

describe("versions, picture and filters", () => {
  it("compares two card lists", () => {
    expect(
      compareDecks(
        [
          { cardId: "a", count: 2 },
          { cardId: "b", count: 1 },
          { cardId: "c", count: 1 },
        ],
        [
          { cardId: "a", count: 3 },
          { cardId: "c", count: 1 },
          { cardId: "d", count: 1 },
        ],
      ),
    ).toEqual([
      { cardId: "a", from: 2, to: 3 },
      { cardId: "b", from: 1, to: 0 },
      { cardId: "d", from: 0, to: 1 },
    ]);
  });

  it("orders the picture's cards and keeps its shape reasonable", () => {
    const list = pictureCards(decks[0].cards, named("Tide Warden").id, byId, snap);
    expect(list[0]).toEqual({ card: named("Tide Warden"), count: 0 });
    expect(list).toHaveLength(decks[0].cards.length + 1);
    for (const n of [1, 7, 20, 60]) {
      const g = pictureGrid(n, 5 / 7);
      expect(g.columns * g.rows).toBeGreaterThanOrEqual(n);
      expect(g.width).toBeGreaterThan(100);
    }
  });

  it("filters by keyword, rarity, tag and cost", () => {
    const pass = (c: Card, f: Partial<typeof NO_COLLECTION_FILTERS>) => passes(c, typeOf(c), { ...NO_COLLECTION_FILTERS, ...f }, snap);
    const scout = named("Ember Scout");
    expect(pass(scout, { minCost: "1", maxCost: "1" })).toBe(true);
    expect(pass(scout, { minCost: "2" })).toBe(false);
    const common = snap.rarities.find((r) => r.name === "Common")!.id;
    expect(pass(scout, { rarityId: common })).toBe(true);
    expect(pass(scout, { rarityId: "other" })).toBe(false);
    const kw = snap.keywords[0];
    const text = typeOf(scout)!.data.fields.find((f) => f.kind === "longText" || f.kind === "text")!.id;
    const written = { ...scout, values: { ...scout.values, [text]: `Has {${kw.name}}` } };
    expect(pass(written, { keywordId: kw.id })).toBe(true);
    expect(pass(scout, { tag: "no such tag" })).toBe(false);
  });
});

describe("in the Deck Builder", () => {
  beforeEach(() => {
    cleanup();
    localStorage.clear();
    [mockApi, mockStudio].forEach((m) => Object.values(m).forEach((f) => f.mockReset()));
    mockApi.getAppInfo.mockResolvedValue(info);
    mockApi.getConfig.mockResolvedValue(config);
    mockApi.currentProject.mockResolvedValue(projectView);
    mockApi.getSetup.mockResolvedValue(snap);
    mockApi.listCards.mockResolvedValue(cards);
    mockApi.listDecks.mockResolvedValue(decks);
    const report = { valid: true, size: 1, minSize: 0, maxSize: null, elements: [], rules: [], problems: [] };
    mockApi.checkDeck.mockResolvedValue(report);
    mockApi.checkDeckCards.mockResolvedValue(report);
    mockApi.logFrontendError.mockResolvedValue(undefined);
  });
  const open = async () => {
    window.location.hash = `#/decks/${decks[0].id}`;
    render(<App />);
    return await screen.findByLabelText("Deck");
  };

  it("deals a hand and draws on", async () => {
    const user = userEvent.setup();
    await open();
    await user.click(screen.getByRole("button", { name: "Sample hands" }));
    const dialog = screen.getByRole("dialog", { name: "Sample hands" });
    const hand = snap.rules.setup.startingHand;
    expect(within(within(dialog).getByRole("list", { name: "Hand" })).getAllByRole("listitem")).toHaveLength(hand);
    const keepButton = within(dialog).queryByRole("button", { name: "Keep" });
    if (keepButton) await user.click(keepButton);
    await user.click(within(dialog).getByRole("button", { name: "Next turn" }));
    await user.click(within(dialog).getByRole("button", { name: "Next turn" }));
    expect(within(dialog).getByText(/^Turn 2:/)).toBeInTheDocument();
    expect(within(dialog).getByRole("table", { name: "Odds by turn" })).toHaveTextContent("Going second");
  });

  it("replaces the deck with a pasted list", async () => {
    const user = userEvent.setup();
    const deck = await open();
    await user.click(screen.getByRole("button", { name: "Deck as text" }));
    const dialog = screen.getByRole("dialog", { name: "Deck as text" });
    const box = within(dialog).getByLabelText("Deck list");
    await user.clear(box);
    await user.click(box);
    await user.paste("2 Ember Scout\n1 Nothing Like This");
    expect(within(dialog).getByText(/left out: 1 Nothing Like This/)).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: /Replace the deck/ }));
    expect(within(deck).getByLabelText("Ember Scout copies")).toHaveTextContent("2");
    expect(screen.getByText("Unsaved changes")).toBeInTheDocument();
    expect(mockApi.saveDeck).not.toHaveBeenCalled();
  });

  it("adds the suggested cards the user keeps, and swaps the others", async () => {
    const user = userEvent.setup();
    const report = { valid: true, size: 40, minSize: 40, maxSize: 40, elements: [], rules: [], problems: [] };
    const plan = (adds: [string, number][]) => ({ adds: adds.map(([n, count]) => ({ cardId: named(n).id, count, reasons: ["few cards cost 2"] })), sizeBefore: 35, target: 40, after: report, learnedFromDecks: 2 });
    mockStudio.finishDeck.mockResolvedValue(plan([["Fireball", 2], ["Tide Warden", 1]]));
    const deck = await open();
    const before = decks[0].cards.find((e) => e.cardId === named("Fireball").id)?.count ?? 0;
    await user.click(screen.getByRole("button", { name: "Finish my deck" }));
    const dialog = screen.getByRole("dialog", { name: "Finish my deck" });
    expect(await within(dialog).findByText(/follow the rules/)).toBeInTheDocument();
    expect(mockStudio.finishDeck.mock.lastCall![0]).toMatchObject({ cards: decks[0].cards, target: null, exclude: [], deckId: decks[0].id });
    expect(within(dialog).getByText(/your 2 other valid decks/)).toBeInTheDocument();
    expect(within(dialog).getAllByText("few cards cost 2")).toHaveLength(2);

    mockStudio.finishDeck.mockResolvedValue(plan([["Fireball", 3]]));
    await user.click(within(dialog).getByRole("button", { name: "Suggest something else for Tide Warden" }));
    await waitFor(() => expect(within(dialog).queryByText("Tide Warden")).not.toBeInTheDocument());
    expect(mockStudio.finishDeck.mock.lastCall![0].exclude).toEqual([named("Tide Warden").id]);
    await user.type(within(dialog).getByLabelText("Cards in the finished deck"), "45");
    await waitFor(() => expect(mockStudio.finishDeck.mock.lastCall![0]).toMatchObject({ target: 45, exclude: [named("Tide Warden").id] }));
    expect(await within(dialog).findByRole("button", { name: "One Fireball more" })).toBeDisabled();
    await user.click(within(dialog).getByRole("button", { name: "One Fireball less" }));
    await user.click(within(dialog).getByRole("button", { name: "Add 2 cards" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(within(deck).getByLabelText("Fireball copies")).toHaveTextContent(String(before + 2));
    expect(screen.getByText("Unsaved changes")).toBeInTheDocument();
    expect(mockApi.saveDeck).not.toHaveBeenCalled();
  });

  it("says so when nothing fits or the deck is whole", async () => {
    const user = userEvent.setup();
    const after = { valid: true, size: 40, minSize: 40, maxSize: 40, elements: [], rules: [], problems: [] };
    mockStudio.finishDeck.mockResolvedValue({ adds: [], sizeBefore: 40, target: 40, after, learnedFromDecks: 0 });
    await open();
    await user.click(screen.getByRole("button", { name: "Finish my deck" }));
    expect(await screen.findByText(/has 40 cards and follows the rules/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Add cards" })).toBeDisabled();
    expect(addCards([{ cardId: "a", count: 98 }], [{ cardId: "a", count: 5 }, { cardId: "b", count: 0 }, { cardId: "c", count: 1 }])).toEqual([
      { cardId: "a", count: 99 },
      { cardId: "c", count: 1 },
    ]);
  });

  it("puts an earlier version back", async () => {
    const user = userEvent.setup();
    const d = decks[0];
    const v = (id: number, list: Deck["cards"], note = "") => ({ id, note, createdAt: "2026-12-01T10:00:00Z", name: d.name, description: "", cards: list, leaderId: d.leaderId ?? null });
    const old = [{ cardId: named("Ember Scout").id, count: 1 }];
    mockStudio.deckVersions.mockResolvedValue([v(2, d.cards), v(1, old, "First try")]);
    mockStudio.restoreDeckVersion.mockResolvedValue({ ...d, cards: old });
    const deck = await open();
    await user.click(screen.getByRole("button", { name: "Versions" }));
    const dialog = screen.getByRole("dialog", { name: "Deck versions" });
    expect(await within(dialog).findByRole("button", { name: /First try/ })).toHaveAttribute("aria-current", "true");
    expect(within(dialog).getByRole("list", { name: "Differences" })).toHaveTextContent("Ember Scout");
    await user.click(within(dialog).getByRole("button", { name: "Put this version back" }));
    await waitFor(() => expect(mockStudio.restoreDeckVersion).toHaveBeenCalledWith(d.id, 1));
    await waitFor(() => expect(within(deck).getByLabelText("Ember Scout copies")).toHaveTextContent("1"));
    expect(screen.queryByText("Unsaved changes")).toBeNull();
  });

  it("filters the collection by cost", async () => {
    const user = userEvent.setup();
    await open();
    const collection = screen.getByLabelText("Collection");
    const before = within(collection).getAllByRole("listitem").length;
    await user.type(within(collection).getByLabelText("Lowest cost"), "3");
    expect(within(collection).getAllByRole("listitem").length).toBeLessThan(before);
    await user.click(within(collection).getByRole("button", { name: "Clear filters" }));
    expect(within(collection).getAllByRole("listitem")).toHaveLength(before);
  });
});
