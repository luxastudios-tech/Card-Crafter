// Battle screen extras: enlarge on hover, cards held in a hand, element
// icons on cards, amount looks, and draw animation planning.
import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Card, MatchCardView, MatchView, TableLayout } from "./api/types";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";
import { TableSurface, type TableCtx } from "./table/TableRenderer";
import { effectiveHoverZoom, handSlot, zoomPlacement } from "./table/battle";
import { CardTile } from "./routes/TestBench";
import { planDraws } from "./vfx/draw";
import { cleanTable } from "./table/designModel";

const baseSnap = demoSnapshot();
const cards = demoCards();
const byName = (n: string): Card => cards.find((c) => c.name === n)!;
const energy = baseSnap.resources.find((r) => r.name === "Energy")!;
const health = baseSnap.resources.find((r) => r.name === "Health")!;

function inst(instance: number, name: string, owner: number): MatchCardView {
  const c = byName(name);
  return { instance, cardId: c.id, name, cardTypeId: c.cardTypeId, owner, controller: owner, values: c.values, changed: [], keywords: [], counters: {}, attachedTo: null, token: false, tapped: false, faceDown: false, hidden: false, activated: [] };
}

function view(): MatchView {
  const zone = (zone: string, name: string, role: MatchView["zones"][number]["role"], owner: number, list: MatchCardView[] | null, count = list?.length ?? 0) => ({
    zone,
    name,
    role,
    owner,
    visibility: role === "deck" ? ("hidden" as const) : role === "hand" ? ("owner" as const) : ("public" as const),
    count,
    cards: list,
  });
  return {
    viewer: { type: "player", player: 0 },
    turn: 1,
    activePlayer: 0,
    firstPlayer: 0,
    phase: { id: "main", name: "Main", index: 2 },
    status: { type: "playing" },
    developerMode: false,
    players: [0, 1].map((index) => ({ index, resources: [{ id: energy.id, name: "Energy", value: 3 }, { id: health.id, name: "Health", value: 15 }], pools: [], outcome: null })),
    zones: [
      zone("deck", "Deck", "deck", 0, null, 10),
      zone("hand", "Hand", "hand", 0, [inst(1, "Fireball", 0), inst(2, "Ember Scout", 0), inst(7, "Moss Golem", 0)]),
      zone("field", "Field", "play", 0, [inst(3, "Spark Archer", 0)]),
      zone("deck", "Deck", "deck", 1, null, 10),
      zone("hand", "Hand", "hand", 1, null, 4),
      zone("field", "Field", "play", 1, [inst(5, "Tide Warden", 1)]),
    ],
    stack: [],
    choice: null,
    responses: false,
    priority: null,
    log: [],
    version: 0,
  };
}

function draw(layout: TableLayout, hoverOn = true) {
  const snap = { ...baseSnap, rules: { ...baseSnap.rules, table: layout } };
  const ctx: TableCtx = { snap, cards: new Map(cards.map((c) => [c.id, c])), view: view(), seat: 0, selected: null, choosing: null, onSelect: () => {}, layout, hoverZoom: effectiveHoverZoom(layout, hoverOn), act: () => {}, dragging: null, setDragging: () => {} };
  return render(<TableSurface ctx={ctx} />);
}

afterEach(() => vi.useRealTimers());

describe("cards held in a hand", () => {
  it("tilts cards symmetrically along a curve", () => {
    const n = 5;
    const slots = Array.from({ length: n }, (_, i) => handSlot(i, n, 40));
    expect(slots[2]).toEqual({ rotate: 0, drop: 0, overlap: 0.42 });
    expect(slots[0].rotate).toBe(-20);
    expect(slots[4].rotate).toBe(20);
    expect(slots[0].drop).toBeGreaterThan(slots[1].drop);
    expect(slots[0].drop).toBe(slots[4].drop);
    // One card stands straight; a big hand tucks cards further under each other.
    expect(handSlot(0, 1)).toEqual({ rotate: 0, drop: 0, overlap: 0 });
    expect(handSlot(0, 12).overlap).toBeGreaterThan(handSlot(0, 5).overlap);
  });

  it("draws a hand zone set to 'held in a hand' with a tilt on each card, and the other hand's backs too", () => {
    draw({ zones: { hand: { display: "hand", spread: 40 } } });
    const mine = screen.getByRole("region", { name: "Hand of Player 1" });
    const list = mine.querySelector(".table-cards.hand")!;
    const slots = [...list.querySelectorAll<HTMLElement>(".table-slot")];
    expect(slots).toHaveLength(3);
    // Three cards: each step is capped at 14 degrees.
    expect(slots[0].style.getPropertyValue("--rot")).toBe("-14deg");
    expect(slots[1].style.getPropertyValue("--rot")).toBe("0deg");
    const theirs = screen.getByRole("region", { name: "Hand of Player 2" });
    expect(theirs.querySelector(".table-cards.hand.far")).not.toBeNull();
    expect(theirs.querySelectorAll(".table-slot")).toHaveLength(4);
  });
});

describe("counters on cards", () => {
  const counted = (counters: Record<string, number>, extra: Partial<MatchCardView> = {}) => ({ ...inst(3, "Spark Archer", 0), counters, ...extra });
  const shown = (c: MatchCardView) => {
    const v = view();
    const snap = baseSnap;
    const ctx: TableCtx = { snap, cards: new Map(cards.map((x) => [x.id, x])), view: { ...v, zones: v.zones.map((z) => (z.zone === "field" && z.owner === 0 ? { ...z, cards: [c] } : z)) }, seat: 0, selected: null, choosing: null, onSelect: () => {}, layout: undefined, act: () => {}, dragging: null, setDragging: () => {}, playable: new Set([3]) };
    return ctx;
  };

  it("draws each counter on the card with its number and name, on the table and the test bench", () => {
    const c = counted({ Debt: 3, Charge: 12 });
    for (const drawn of [<TableSurface ctx={shown(c)} />, <CardTile c={c} ctx={shown(c)} />]) {
      const { unmount } = render(drawn);
      const card = screen.getByRole("button", { name: "Spark Archer (#3)" });
      expect(within(card).getByTitle("Debt: 3")).toHaveTextContent("3Debt");
      expect(within(card).getByTitle("Charge: 12")).toHaveTextContent("12Charge");
      expect(card).toHaveAttribute("aria-description", "Can be played or used now. Counters: Debt 3, Charge 12");
      unmount();
    }
  });

  it("draws nothing on a card without counters", () => {
    const { container } = render(<TableSurface ctx={shown(counted({}))} />);
    expect(container.querySelector(".card-counters")).toBeNull();
    expect(screen.getByRole("button", { name: "Spark Archer (#3)" })).toHaveAttribute("aria-description", "Can be played or used now");
  });
});

describe("enlarge on hover", () => {
  it("shows the card enlarged after the delay, and hides it when the pointer leaves", () => {
    vi.useFakeTimers();
    draw({ zones: { hand: { display: "hand" } }, hoverZoom: { delay: 0.5, size: 60 } });
    const card = screen.getByRole("button", { name: "Fireball (#1)" });
    fireEvent.mouseEnter(card);
    act(() => vi.advanceTimersByTime(300));
    expect(screen.queryByRole("img", { name: "Enlarged Fireball" })).toBeNull();
    act(() => vi.advanceTimersByTime(300));
    expect(screen.getByRole("img", { name: "Enlarged Fireball" })).toBeInTheDocument();
    fireEvent.mouseLeave(card);
    expect(screen.queryByRole("img", { name: "Enlarged Fireball" })).toBeNull();
  });

  it("only enlarges hand cards unless every zone is on, and never when it is off", () => {
    vi.useFakeTimers();
    const { unmount } = draw({ hoverZoom: { delay: 0, size: 50 } });
    fireEvent.mouseEnter(screen.getByRole("button", { name: "Spark Archer (#3)" }));
    expect(screen.queryByRole("img", { name: "Enlarged Spark Archer" })).toBeNull();
    unmount();
    const second = draw({ hoverZoom: { delay: 0, size: 50, allZones: true } });
    fireEvent.mouseEnter(screen.getByRole("button", { name: "Spark Archer (#3)" }));
    expect(screen.getByRole("img", { name: "Enlarged Spark Archer" })).toBeInTheDocument();
    second.unmount();
    // Off at the table: never enlarged, and the name shows as a tooltip instead.
    draw({ hoverZoom: { delay: 0, size: 50, allZones: true } }, false);
    const fireball = screen.getByRole("button", { name: "Fireball (#1)" });
    expect(fireball).toHaveAttribute("title", "Fireball");
    fireEvent.mouseEnter(fireball);
    act(() => vi.advanceTimersByTime(5000));
    expect(screen.queryByRole("img", { name: /Enlarged/ })).toBeNull();
  });

  it("is on by default for every face-up card when the game's rules say nothing, with no name tooltip", () => {
    vi.useFakeTimers();
    draw({});
    const archer = screen.getByRole("button", { name: "Spark Archer (#3)" });
    expect(archer).not.toHaveAttribute("title");
    fireEvent.mouseEnter(archer);
    act(() => vi.advanceTimersByTime(600));
    const big = screen.getByRole("img", { name: "Enlarged Spark Archer" });
    // The real card face, drawn by the card renderer, not just its name.
    expect(big.querySelector("svg")).not.toBeNull();
  });

  it("enlarges cards on the test bench too", () => {
    vi.useFakeTimers();
    const snap = { ...baseSnap, rules: { ...baseSnap.rules, table: {} } };
    const v = view();
    const c = v.zones.flatMap((z) => z.cards ?? []).find((x) => x.name === "Fireball")!;
    const ctx = { snap, cards: new Map(cards.map((x) => [x.id, x])), view: v, seat: 0, selected: null, choosing: null, onSelect: () => {}, hoverZoom: effectiveHoverZoom({}, true) };
    render(<ul><CardTile c={c} ctx={ctx} role="hand" /></ul>);
    fireEvent.mouseEnter(screen.getByRole("button", { name: "Fireball (#1)" }));
    act(() => vi.advanceTimersByTime(600));
    expect(screen.getByRole("img", { name: "Enlarged Fireball" }).querySelector("svg")).not.toBeNull();
  });

  it("places the enlarged card above, below or beside the card, inside the window", () => {
    const view = { width: 1000, height: 800 };
    // Room above: centred over the card.
    expect(zoomPlacement({ left: 450, top: 600, width: 100, height: 140 }, 200, 280, view)).toEqual({ left: 400, top: 308 });
    // At the top: below it.
    expect(zoomPlacement({ left: 0, top: 20, width: 100, height: 140 }, 200, 280, view)).toEqual({ left: 8, top: 172 });
    // Too tall for either: beside it.
    const side = zoomPlacement({ left: 100, top: 300, width: 100, height: 140 }, 300, 600, view);
    expect(side.left).toBe(212);
  });
});

describe("elements and amounts", () => {
  it("shows element icons on cards only when the game turns them on", () => {
    const { unmount } = draw({});
    expect(document.querySelector(".table-card-elements")).toBeNull();
    unmount();
    draw({ showElements: true });
    const card = screen.getByRole("button", { name: "Fireball (#1)" });
    expect(within(card).getByLabelText(/^Elements: /)).toBeInTheDocument();
  });

  it("draws amounts as bars, pips or not at all", () => {
    draw({ amounts: { [health.id]: { style: "bar", max: 20, color: "#ff0000" }, [energy.id]: { style: "pips" } } });
    const meters = screen.getAllByRole("meter", { name: "Health of Player 1 meter" });
    expect(meters[0]).toHaveAttribute("aria-valuenow", "15");
    expect(meters[0]).toHaveAttribute("aria-valuemax", "20");
    const pips = document.querySelectorAll(".table-amount.style-pips");
    expect(pips.length).toBe(2);
    expect(pips[0].querySelectorAll(".table-pip:not(.spent)")).toHaveLength(3);
    // The number is still there for screen readers.
    expect(screen.getAllByLabelText("Energy of Player 1")[0]).toHaveTextContent("3");
  });

  it("hides an amount from players", () => {
    draw({ amounts: { [energy.id]: { style: "hidden" } } });
    expect(screen.queryByLabelText("Energy of Player 1")).toBeNull();
    expect(screen.getAllByLabelText("Health of Player 1")[0]).toHaveTextContent("15");
  });

  it("keeps the new settings when the table is cleaned, and drops empty ones", () => {
    const t = cleanTable({ hoverZoom: { delay: 1, size: 50 }, showElements: true, amounts: { a: { style: "number" }, b: { style: "bar", max: 10 } }, zones: { deck: { drawMotion: "slide", drawEffect: {} }, pile: { drawMotion: "flip", spread: 20 } } });
    expect(t).toEqual({ hoverZoom: { delay: 1, size: 50 }, showElements: true, amounts: { b: { style: "bar", max: 10 } }, zones: { pile: { drawMotion: "flip", spread: 20 } } });
  });
});

describe("draw animations", () => {
  const moved = (seq: number, from: string, to: string, instance: number | null, owner = 0) => ({ seq, turn: 1, text: "", event: { type: "cardMoved", instance, cardId: null, from: { zone: from, owner }, to: { zone: to, owner }, cause: "draw" } });

  it("plans a draw for each card that moves into a hand, with the source zone's motion and effect", () => {
    const v = view();
    const plan = planDraws(
      [moved(1, "deck", "hand", 9), moved(2, "field", "deck", 3), moved(3, "deck", "hand", null, 1), moved(4, "field", "hand", 3)],
      v,
      { zones: { deck: { drawMotion: "flip", drawEffect: { effect: "fx1" } }, field: { drawMotion: "none" } } },
    );
    expect(plan).toEqual([
      { instance: 9, from: { zone: "deck", owner: 0 }, to: { zone: "hand", owner: 0 }, motion: "flip", effect: { effect: "fx1" } },
      { instance: null, from: { zone: "deck", owner: 1 }, to: { zone: "hand", owner: 1 }, motion: "flip", effect: { effect: "fx1" } },
    ]);
  });

  it("slides by default, and skips a zone with no movement and no effect", () => {
    const v = view();
    expect(planDraws([moved(1, "deck", "hand", 9)], v, undefined)[0].motion).toBe("slide");
    expect(planDraws([moved(1, "deck", "hand", 9)], v, { zones: { deck: { drawMotion: "none" } } })).toEqual([]);
    expect(planDraws([moved(1, "deck", "hand", 9)], v, { zones: { deck: { drawMotion: "none", drawEffect: { off: true } } } })).toEqual([]);
  });
});
