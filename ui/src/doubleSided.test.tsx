// Double-sided cards: the back side in the card editor and on the table.
import { act, fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { config, info, projectView } from "./test/fixtures";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";
import type { Card, CardQuery, MatchCardView, MatchView } from "./api/types";
import { CARD_BACK_KEY } from "./api/types";
import { effectLibrary } from "./test/effectLibrary";
import { TableSurface, type TableCtx } from "./table/TableRenderer";
import { effectiveHoverZoom } from "./table/battle";
import { backSideCard, matchSides } from "./render/back";
import { Inspector } from "./routes/TestBench";

const mockApi = vi.hoisted(() => ({
  getAppInfo: vi.fn(),
  getConfig: vi.fn(),
  currentProject: vi.fn(),
  listAssets: vi.fn(),
  getSetup: vi.fn(),
  queryCards: vi.fn(),
  listCards: vi.fn(),
  getCard: vi.fn(),
  saveCard: vi.fn(),
  effectLibrary: vi.fn(),
  logFrontendError: vi.fn(),
  generatorCardNotes: vi.fn(),
}));

vi.mock("./api/client", async (orig) => {
  const actual = await orig<typeof import("./api/client")>();
  return { ...actual, api: mockApi };
});

import { App } from "./App";

const snap = demoSnapshot();
const cards = demoCards();
const byName = (n: string) => cards.find((c) => c.name === n)!;

beforeEach(() => {
  Object.values(mockApi).forEach((f) => f.mockReset());
  localStorage.clear();
  mockApi.getAppInfo.mockResolvedValue(info);
  mockApi.getConfig.mockResolvedValue(config);
  mockApi.currentProject.mockResolvedValue(projectView);
  mockApi.listAssets.mockResolvedValue([]);
  mockApi.getSetup.mockResolvedValue(snap);
  mockApi.queryCards.mockImplementation(async (q: CardQuery) => ({ cards: q.trashed ? [] : cards, total: cards.length }));
  mockApi.listCards.mockResolvedValue(cards);
  mockApi.logFrontendError.mockResolvedValue(undefined);
  mockApi.effectLibrary.mockResolvedValue(effectLibrary);
  mockApi.generatorCardNotes.mockRejectedValue(new Error("none"));
});

afterEach(() => vi.useRealTimers());

function go(hash: string) {
  window.location.hash = hash;
  render(<App />);
}

describe("back sides in the card editor", () => {
  it("is off by default; ticking it adds a back form and a Front/Back switch, and saves the back", async () => {
    const user = userEvent.setup();
    const scout = byName("Ember Scout");
    mockApi.getCard.mockResolvedValue(scout);
    go(`#/cards/${scout.id}`);
    await screen.findByDisplayValue("Ember Scout");
    const box = screen.getByRole("checkbox", { name: "This card has a back side" });
    expect(box).not.toBeChecked();
    expect(screen.queryByRole("group", { name: "Side shown" })).toBeNull();
    await user.click(box);
    expect(screen.getByRole("group", { name: "Side shown" })).toBeInTheDocument();
    await user.click(screen.getByRole("tab", { name: "Card configuration" }));
    const form = screen.getByRole("group", { name: "Back side" });
    await user.selectOptions(within(form).getByLabelText("The back side is"), "face");
    await user.type(within(form).getByLabelText("Name on the back"), "Inferno Scout");
    await user.clear(within(form).getByLabelText("Back: Attack"));
    await user.type(within(form).getByLabelText("Back: Attack"), "5");
    // The preview turns over to the back side.
    await user.click(screen.getByRole("button", { name: "Back" }));
    const preview = screen.getByRole("complementary", { name: "Card preview" });
    expect(within(preview).getByRole("img", { name: "Inferno Scout" })).toBeInTheDocument();
    expect(within(preview).getByText(/^Back side:/)).toBeInTheDocument();
    mockApi.saveCard.mockImplementation(async (c: Card) => ({ ...scout, ...c, parked: {} }));
    await user.click(screen.getByRole("button", { name: "Save" }));
    const sent = mockApi.saveCard.mock.calls[0]?.[0];
    expect(sent, screen.queryByText(/Fix/)?.textContent ?? "").toBeTruthy();
    expect(sent.values[CARD_BACK_KEY]).toMatchObject({ mode: "face", name: "Inferno Scout", values: { attack: 5 } });
  });

  it("turning it off keeps the back's work but marks it off", async () => {
    const user = userEvent.setup();
    const scout = { ...byName("Ember Scout") };
    scout.values = { ...scout.values, [CARD_BACK_KEY]: { mode: "info", values: { rules: "More text" } } };
    mockApi.getCard.mockResolvedValue(scout);
    go(`#/cards/${scout.id}`);
    await screen.findByDisplayValue("Ember Scout");
    const box = screen.getByRole("checkbox", { name: "This card has a back side" });
    expect(box).toBeChecked();
    await user.click(box);
    mockApi.saveCard.mockImplementation(async (c: Card) => ({ ...scout, ...c, parked: {} }));
    await user.click(screen.getByRole("button", { name: "Save" }));
    expect(mockApi.saveCard.mock.calls[0][0].values[CARD_BACK_KEY]).toEqual({ mode: "info", values: { rules: "More text" }, enabled: false });
  });
});

describe("back sides on the table", () => {
  const archer = byName("Spark Archer");
  const twoSided: Card = { ...archer, values: { ...archer.values, [CARD_BACK_KEY]: { mode: "face", name: "Storm Archer", values: { ...archer.values, attack: 9 } } } };
  const list = cards.map((c) => (c.id === archer.id ? twoSided : c));
  const map = new Map(list.map((c) => [c.id, c]));

  function inst(c: Card, flipped: boolean, extra: Partial<MatchCardView> = {}): MatchCardView {
    const face = flipped ? backSideCard(c, snap)! : c;
    return { instance: 3, cardId: face.id, name: face.name, cardTypeId: face.cardTypeId, owner: 0, controller: 0, values: face.values, changed: [], keywords: [], counters: {}, attachedTo: null, token: false, tapped: false, faceDown: false, hidden: false, activated: [], flipped, canFlip: true, ...extra };
  }

  function ctxFor(card: MatchCardView): TableCtx {
    const v: MatchView = {
      viewer: { type: "player", player: 1 },
      turn: 1,
      activePlayer: 0,
      firstPlayer: 0,
      phase: { id: "main", name: "Main", index: 0 },
      status: { type: "playing" },
      developerMode: false,
      players: [0, 1].map((index) => ({ index, resources: [], pools: [], outcome: null })),
      zones: [{ zone: "field", name: "Field", role: "play", owner: 0, visibility: "public", count: 1, cards: [card] }],
      stack: [],
      choice: null,
      responses: false,
      priority: null,
      log: [],
      version: 0,
    };
    const layout = { hoverZoom: { delay: 0, size: 50, allZones: true } };
    const s = { ...snap, rules: { ...snap.rules, table: layout } };
    const ctx: TableCtx = { snap: s, cards: map, view: v, seat: 1, selected: null, choosing: null, onSelect: () => {}, layout, hoverZoom: effectiveHoverZoom(layout, true), act: () => {}, dragging: null, setDragging: () => {} };
    return ctx;
  }

  const draw = (card: MatchCardView) => render(<TableSurface ctx={ctxFor(card)} />);

  const details = (card: MatchCardView) => {
    const ctx = ctxFor(card);
    return <Inspector c={card} ctx={ctx} act={ctx.act} zones={ctx.view.zones} />;
  };

  it("works out both sides of a card in a match", () => {
    expect(matchSides(archer.id, map, snap).other?.name).toBe("Storm Archer");
    const flipped = matchSides(`${archer.id}#back`, map, snap);
    expect(flipped.face?.name).toBe("Storm Archer");
    expect(flipped.other?.id).toBe(archer.id);
  });

  it("enlarges both sides for every player who can see the front", () => {
    draw(inst(twoSided, false));
    fireEvent.mouseEnter(screen.getByRole("button", { name: "Spark Archer (#3)" }));
    const big = screen.getByRole("img", { name: "Enlarged Spark Archer, both sides" });
    expect(within(big).getByLabelText("Other side: Storm Archer")).toBeInTheDocument();
  });

  it("draws a flipped card as its back side, or as the card back until enlarged", () => {
    vi.useFakeTimers();
    const { unmount } = draw(inst(twoSided, true));
    const card = screen.getByRole("button", { name: "Storm Archer (#3)" });
    expect(within(card).getByText("flipped")).toBeInTheDocument();
    expect(within(card).getByRole("img", { name: "Storm Archer" })).toBeInTheDocument();
    unmount();
    const hidden = { ...twoSided, values: { ...twoSided.values, [CARD_BACK_KEY]: { ...(twoSided.values[CARD_BACK_KEY] as object), smallView: "cardBack" } } };
    map.set(archer.id, hidden);
    draw(inst(hidden, true));
    const small = screen.getByRole("button", { name: "Storm Archer (#3)" });
    expect(within(small).queryByRole("img", { name: "Storm Archer" })).toBeNull();
    fireEvent.mouseEnter(small);
    act(() => vi.advanceTimersByTime(10));
    expect(screen.getByRole("img", { name: "Enlarged Storm Archer, both sides" })).toBeInTheDocument();
    map.set(archer.id, twoSided);
  });

  it("shows nothing of a hidden card", () => {
    draw(inst(twoSided, false, { hidden: true, cardId: "", name: "", canFlip: false }));
    const card = screen.getByRole("button", { name: "Face-down card (#3)" });
    fireEvent.mouseEnter(card);
    expect(screen.queryByRole("img", { name: /Enlarged/ })).toBeNull();
  });

  it("turns a card over in its details, an opponent's too, without flipping it", async () => {
    const user = userEvent.setup();
    const { rerender } = render(details(inst(twoSided, false)));
    expect(screen.getByRole("img", { name: "Spark Archer" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Back" }));
    expect(screen.getByRole("img", { name: "Storm Archer" })).toBeInTheDocument();
    expect(screen.queryByRole("img", { name: "Spark Archer" })).toBeNull();
    // Another card's details start on the side that is up.
    rerender(details(inst(twoSided, false, { instance: 4 })));
    expect(screen.getByRole("img", { name: "Spark Archer" })).toBeInTheDocument();
    // A flipped card has its back side up, and turns to its front.
    rerender(details(inst(twoSided, true)));
    expect(screen.getByRole("button", { name: "Back" })).toHaveAttribute("aria-pressed", "true");
    await user.click(screen.getByRole("button", { name: "Front" }));
    expect(screen.getByRole("img", { name: "Spark Archer" })).toBeInTheDocument();
  });

  it("shows the back of a card that only holds more information", async () => {
    const info: Card = { ...archer, values: { ...archer.values, [CARD_BACK_KEY]: { mode: "info", values: {} } } };
    map.set(archer.id, info);
    render(details(inst(info, false, { canFlip: false })));
    await userEvent.setup().click(screen.getByRole("button", { name: "Back" }));
    expect(screen.getByRole("button", { name: "Back" })).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByRole("img", { name: "Spark Archer" })).toBeInTheDocument();
    map.set(archer.id, twoSided);
  });

  it("offers no other side for one-sided and hidden cards", () => {
    const { rerender } = render(details(inst(byName("Ember Scout"), false)));
    expect(screen.queryByRole("group", { name: "Side shown" })).toBeNull();
    rerender(details(inst(twoSided, false, { hidden: true })));
    expect(screen.queryByRole("group", { name: "Side shown" })).toBeNull();
    expect(screen.queryByRole("img", { name: /Archer/ })).toBeNull();
  });
});
