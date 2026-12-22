import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useRef } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { BenchView, MatchCardView, MatchLogLine, MatchStackView, MatchView } from "./api/types";
import { demoSnapshot } from "./test/demoSnapshot";

const mockMatch = vi.hoisted(() => ({ coach: vi.fn(), addNote: vi.fn(), editNote: vi.fn() }));
vi.mock("./table/matchTools", async (orig) => ({ ...(await orig<typeof import("./table/matchTools")>()), matchApi: mockMatch }));

import { TableArrows, arrowKey, arrowPath, edgePoint, eventArrows, standingArrows } from "./table/Arrows";
import { CardHelpBody, explainSteps, hasCardHelp, helpLeft, keywordHelp } from "./table/CardHelp";
import { playableCards, usableAbilities, useMatchTools, type MatchToolsInput } from "./table/MatchTools";

const snap = demoSnapshot();

const view = (patch: Partial<MatchView> = {}): MatchView => ({
  viewer: { type: "player", player: 0 },
  turn: 3,
  activePlayer: 0,
  firstPlayer: 0,
  phase: { id: "main", name: "Main", index: 2 },
  status: { type: "playing" },
  developerMode: false,
  players: [],
  zones: [],
  stack: [],
  choice: null,
  responses: false,
  priority: null,
  log: [],
  version: 4,
  ...patch,
});
const table = (patch: Partial<BenchView> = {}, v: Partial<MatchView> = {}): BenchView => ({ view: view(v), seed: 1, decks: [[], []], commands: 4, toAct: 0, ...patch });
const entry = (patch: Partial<MatchStackView>): MatchStackView => ({ id: 1, controller: 0, source: 3, cardId: null, ability: "Attack", text: "", targets: [], respondsTo: null, answered: false, ...patch });
const card = (patch: Partial<MatchCardView>): MatchCardView => ({ instance: 1, cardId: "x", name: "Scout", cardTypeId: "", owner: 0, controller: 0, values: {}, changed: [], keywords: [], counters: {}, attachedTo: null, token: false, activated: [], tapped: false, faceDown: false, hidden: false, ...patch });
const onCard = (instance: number) => ({ type: "card" as const, instance, cardId: null, name: null });

beforeEach(() => {
  Object.values(mockMatch).forEach((f) => f.mockReset());
  localStorage.clear();
});

describe("arrows", () => {
  it("point from an attack to its target and from blockers to the attacker", () => {
    const v = view({
      stack: [
        entry({
          targets: [
            { key: "target", values: [{ type: "player", player: 1 }] },
            { key: "blocker", block: true, values: [onCard(9)] },
          ],
        }),
      ],
    });
    expect(standingArrows(v, null).map(arrowKey)).toEqual(["target:c3>p1", "block:c9>c3"]);
  });

  it("start at the player when the source card is not known", () => {
    expect(standingArrows(view({ stack: [entry({ source: null, controller: 1, targets: [{ key: "t", values: [onCard(2)] }] })] }), null).map(arrowKey)).toEqual(["target:p1>c2"]);
  });

  it("follow the picks of a choice", () => {
    const v = view({ choice: { player: 0, prompt: "", min: 1, max: 2, source: 7, options: [onCard(2), onCard(3), { type: "player", player: 1 }] } });
    expect(standingArrows(v, new Set([3, -2])).map(arrowKey)).toEqual(["pick:c7>c3", "pick:c7>p1"]);
    expect(standingArrows(v, null)).toEqual([]);
  });

  it("show what just happened once, and never from a card to itself", () => {
    const line = (event: unknown): MatchLogLine => ({ seq: 1, turn: 1, text: "", event: event as MatchLogLine["event"] });
    const a = eventArrows([
      line({ type: "attacked", attacker: 3, target: null, targetPlayer: 0 }),
      line({ type: "effectApplied", source: 3, targets: [{ type: "player", player: 0 }, { type: "card", instance: 3 }] }),
      line({ type: "blocked", attacker: 3, blocker: 8 }),
      line({ type: "phaseStarted" }),
    ]);
    expect(a.map(arrowKey)).toEqual(["target:c3>p0", "block:c8>c3"]);
  });

  it("end at the edge of a card, not under it", () => {
    const a = { left: 0, top: 0, width: 100, height: 100 };
    const b = { left: 300, top: 0, width: 100, height: 100 };
    expect(edgePoint(a, b)).toEqual({ x: 100, y: 50 });
    expect(arrowPath(a, b)).toMatch(/^M 90 50 Q .* 296 50$/);
  });
});

describe("card help", () => {
  it("explains a changed number step by step", () => {
    expect(
      explainSteps({
        field: "attack",
        label: "Attack",
        printed: 2,
        now: 5,
        parts: [
          { kind: "add", amount: 1, from: ["Tide Warden"], lasts: "turn" },
          { kind: "add", amount: 2, from: ["Iron Blade"], lasts: "whileThere" },
          { kind: "damage", amount: -2, from: ["Fireball"] },
          { kind: "set", value: 4 },
          { kind: "add", amount: 1, own: true },
        ],
      }),
    ).toEqual(["2 printed", "+1 from Tide Warden until the end of the turn", "+2 from Iron Blade while it stays there", "−2 damage from Fireball", "set to 4", "+1 from its own ability"]);
  });

  it("says what a keyword means with its value", () => {
    const rally = snap.keywords.find((k) => k.name === "Rally")!;
    const k = { id: rally.id, name: "Rally", values: { amount: 2 } };
    expect(keywordHelp(k, snap)).toEqual({ name: "Rally 2", text: rally.data.reminderText, values: ["Amount: 2"] });
    render(<CardHelpBody c={card({ keywords: [k, { id: "gone", name: "Odd", values: {} }] })} snap={snap} />);
    expect(screen.getByText("Rally 2")).toBeInTheDocument();
    expect(screen.getByText("This keyword has no explanation yet.")).toBeInTheDocument();
  });

  it("is not offered for hidden or plain cards, and stays on screen", () => {
    expect(hasCardHelp(card({}))).toBe(false);
    expect(hasCardHelp(card({ hidden: true, keywords: [{ id: "a", name: "A", values: {} }] }))).toBe(false);
    expect(helpLeft({ left: 100, width: 200 }, 1280)).toBe(310);
    expect(helpLeft({ left: 900, width: 300 }, 1280)).toBe(620);
    expect(helpLeft({ left: 10, width: 300 }, 400)).toBe(122);
  });
});

describe("what can be played", () => {
  it("comes from the player's own view, else from the developer hints", () => {
    const actions = { play: [{ instance: 2, zones: [] }], activate: [{ instance: 5, ability: "a" }], pass: false, nextPhase: true, endTurn: true, choose: false, concede: true, reveal: [8] };
    expect([...playableCards(table({}, { actions }))]).toEqual([2, 5, 8]);
    expect([...playableCards(table({ hints: actions }))]).toEqual([2, 5, 8]);
    expect([...usableAbilities(table({ hints: actions }))]).toEqual(["5:a"]);
    expect(playableCards(table()).size).toBe(0);
  });
});

function Tools(p: Partial<MatchToolsInput> & { table: BenchView }) {
  const t = useMatchTools({ place: "bench", viewer: { type: "developer" }, busy: false, player: 0, coach: true, notes: true, noteName: () => "A vs B", onView: vi.fn(), act: vi.fn(), ...p });
  return (
    <div data-paused={t.paused} data-coached={[...t.coached].join()} data-testid="tools">
      {t.bar}
      {t.panel}
      {t.list}
      <input aria-label="Somewhere else" />
    </div>
  );
}

describe("coach", () => {
  const tip = { player: 0, version: 4, command: { type: "endTurn" as const }, text: "Play Ember Scout", reason: "to get a card out", cards: [2] };

  it("shows a move, points at its card and plays it when asked to", async () => {
    mockMatch.coach.mockResolvedValue(tip);
    const act = vi.fn();
    render(<Tools table={table()} act={act} />);
    await userEvent.click(screen.getByRole("button", { name: "Suggest a move" }));
    const box = await screen.findByRole("status", { name: "Suggested move" });
    expect(box).toHaveTextContent("Play Ember Scout · to get a card out");
    expect(screen.getByTestId("tools").dataset.coached).toBe("2");
    expect(act).not.toHaveBeenCalled();
    await userEvent.click(within(box).getByRole("button", { name: "Do it" }));
    expect(act).toHaveBeenCalledWith({ type: "endTurn" }, 0);
    expect(screen.queryByRole("status", { name: "Suggested move" })).toBeNull();
  });

  it("drops a tip once the match moved on", async () => {
    mockMatch.coach.mockResolvedValue(tip);
    const { rerender } = render(<Tools table={table()} />);
    await userEvent.click(screen.getByRole("button", { name: "Suggest a move" }));
    await screen.findByText("Play Ember Scout");
    rerender(<Tools table={table({}, { version: 5 })} />);
    expect(screen.queryByText("Play Ember Scout")).toBeNull();
  });

  it("is off when it is not the player's move, and absent where the game has none", () => {
    const { rerender } = render(<Tools table={table({ toAct: 1 })} />);
    expect(screen.getByRole("button", { name: "Suggest a move" })).toBeDisabled();
    rerender(<Tools table={table()} coach={false} />);
    expect(screen.queryByRole("button", { name: "Suggest a move" })).toBeNull();
  });
});

describe("playtest notes", () => {
  const notes = [{ id: 1, step: 2, turn: 1, text: "Too slow" }];

  it("N pins a note to this moment and holds the match while it is written", async () => {
    const after = table({ notes });
    mockMatch.addNote.mockResolvedValue(after);
    const onView = vi.fn();
    render(<Tools table={table()} onView={onView} />);
    await userEvent.keyboard("n");
    const box = screen.getByRole("textbox", { name: "Note on this moment (step 4)" });
    expect(box).toHaveFocus();
    expect(screen.getByTestId("tools").dataset.paused).toBe("true");
    await userEvent.type(box, "never mind");
    await userEvent.click(screen.getByRole("button", { name: "Save note" }));
    expect(mockMatch.addNote).toHaveBeenCalledWith("bench", 4, "never mind", "A vs B", null, { type: "developer" });
    await waitFor(() => expect(onView).toHaveBeenCalledWith(after));
    expect(screen.getByTestId("tools").dataset.paused).toBe("false");
  });

  it("does not open while typing elsewhere, or in a published game", async () => {
    const { rerender } = render(<Tools table={table()} />);
    await userEvent.type(screen.getByLabelText("Somewhere else"), "n");
    expect(screen.queryByRole("form")).toBeNull();
    screen.getByLabelText<HTMLInputElement>("Somewhere else").blur();
    rerender(<Tools table={table({ notes })} notes={false} />);
    await userEvent.keyboard("n");
    expect(screen.queryByRole("form")).toBeNull();
    expect(screen.queryByText("Too slow")).toBeNull();
  });

  it("keeps the text when saving fails", async () => {
    mockMatch.addNote.mockRejectedValue({ code: "io", message: "disk full" });
    render(<Tools table={table()} />);
    await userEvent.click(screen.getByRole("button", { name: "Add note" }));
    await userEvent.type(screen.getByRole("textbox", { name: /Note on this moment/ }), "hello");
    await userEvent.click(screen.getByRole("button", { name: "Save note" }));
    expect(await screen.findByText("disk full")).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: /Note on this moment/ })).toHaveValue("hello");
  });

  it("jumps back, edits and deletes after asking", async () => {
    const onJump = vi.fn();
    mockMatch.editNote.mockResolvedValue(table());
    render(<Tools table={table({ notes })} onJump={onJump} />);
    await userEvent.click(screen.getByRole("button", { name: "Turn 1, step 2" }));
    expect(onJump).toHaveBeenCalledWith(2);
    await userEvent.click(screen.getByRole("button", { name: "Edit the note on step 2" }));
    const box = screen.getByRole("textbox", { name: "Edit the note on step 2" });
    await userEvent.type(box, "!");
    await userEvent.click(screen.getByRole("button", { name: "Save note" }));
    expect(mockMatch.editNote).toHaveBeenCalledWith("bench", 1, "Too slow!", null, { type: "developer" });
    await userEvent.click(screen.getByRole("button", { name: "Delete the note on step 2" }));
    await userEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Delete note" }));
    expect(mockMatch.editNote).toHaveBeenLastCalledWith("bench", 1, null, null, { type: "developer" });
  });
});

describe("help switches", () => {
  it("are on at first and remembered", async () => {
    const actions = { play: [{ instance: 2, zones: [] }], activate: [], pass: false, nextPhase: true, endTurn: true, choose: false, concede: true };
    const { unmount } = render(<Tools table={table({ hints: actions })} />);
    const box = screen.getByRole("checkbox", { name: "Highlight cards I can play or use" });
    expect(box).toBeChecked();
    await userEvent.click(box);
    unmount();
    render(<Tools table={table({ hints: actions })} />);
    expect(screen.getByRole("checkbox", { name: "Highlight cards I can play or use" })).not.toBeChecked();
    expect(screen.getByRole("checkbox", { name: "Arrows to what is targeted" })).toBeChecked();
  });
});

describe("arrows on a table", () => {
  function Table({ v }: { v: MatchView }) {
    const root = useRef<HTMLDivElement>(null);
    return (
      <div ref={root}>
        <button data-instance="3" />
        <div data-player="1" />
        <TableArrows root={root} view={v} picked={null} />
      </div>
    );
  }
  it("flash for an attack that resolved at once, from the first action on", () => {
    vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockReturnValue({ left: 10, top: 10, width: 50, height: 70 } as DOMRect);
    const line = (seq: number, event?: unknown): MatchLogLine => ({ seq, turn: 1, text: "", event: event as MatchLogLine["event"] });
    const { container, rerender } = render(<Table v={view({ log: [line(1)] })} />);
    expect(container.querySelector("[data-arrow]")).toBeNull();
    rerender(<Table v={view({ log: [line(1), line(2, { type: "attacked", attacker: 3, target: null, targetPlayer: 1 })] })} />);
    expect(container.querySelector('[data-arrow="target:c3>p1"]')).not.toBeNull();
    vi.restoreAllMocks();
  });
});
