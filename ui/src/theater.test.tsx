import { act, fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", async (orig) => ({ ...(await orig<object>()), invoke }));
const dialogs = vi.hoisted(() => ({ pickReplay: vi.fn(), saveReplay: vi.fn() }));
vi.mock("./api/dialogs", () => ({ dialogs }));

import type { MatchLogLine, SetupSnapshot } from "./api/types";
import { actionAvailable } from "./frontend/model";
import { PlayerReplays } from "./player/PlayerReplays";
import { nextTurn, previousTurn, stepTime, turnAt } from "./theater/model";
import { ReplayTheater } from "./theater/ReplayTheater";

const turns = [
  { turn: 1, player: 0, step: 0 },
  { turn: 2, player: 1, step: 3 },
  { turn: 3, player: 0, step: 5 },
];

describe("moving through a match", () => {
  it("finds the turn a step belongs to", () => {
    expect([0, 2, 3, 4, 5, 9].map((s) => turnAt(turns, s))).toEqual([0, 0, 1, 1, 2, 2]);
    expect(turnAt([{ turn: 1, player: 0, step: 2 }], 1)).toBe(-1);
  });
  it("goes to the start of this turn first, then to the one before", () => {
    expect(previousTurn(turns, 4)).toBe(3);
    expect(previousTurn(turns, 3)).toBe(0);
    expect(previousTurn(turns, 0)).toBe(0);
  });
  it("goes to the next turn, or the end after the last one", () => {
    expect(nextTurn(turns, 1, 8)).toBe(3);
    expect(nextTurn(turns, 6, 8)).toBe(8);
  });
  it("gives busy steps more time, within reason", () => {
    expect(stepTime(0)).toBeLessThan(stepTime(1));
    expect(stepTime(3)).toBeGreaterThan(stepTime(1));
    expect(stepTime(50)).toBe(stepTime(5));
  });
});

const line = (seq: number, text: string): MatchLogLine => ({ seq, turn: 1, text, event: { type: "note" } }) as unknown as MatchLogLine;
const snap = { rules: { zones: [], phases: [], deck: {}, table: {} }, cardTypes: [], elements: [], resources: [], scenarios: [], keywords: [] } as unknown as SetupSnapshot;

/** The match as the core shows it: one log line a step, over after step 6. */
const boardAt = (step: number, viewer: unknown) => ({
  view: {
    viewer,
    turn: turns[turnAt(turns, step)].turn,
    activePlayer: turns[turnAt(turns, step)].player,
    phase: { id: "main", name: "Main", index: 0 },
    status: step === 6 ? { type: "finished", winners: [1], reason: "conceded" } : { type: "playing" },
    developerMode: false,
    players: [0, 1].map((index) => ({ index, name: "", resources: [], pools: [], elements: [] })),
    zones: [],
    stack: [],
    choice: null,
    priority: null,
    log: Array.from({ length: step + 1 }, (_, i) => line(i, `Move ${i}`)),
    version: step,
  },
  seed: 1,
  decks: [],
  commands: step,
  toAct: 0,
});

let opened: unknown;
beforeEach(() => {
  opened = { steps: 6, turns, players: ["Kim", ""], winners: [1] };
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string, args: { step: number; viewer: unknown }) => {
    if (cmd === "open_theater") {
      if (opened instanceof Error) throw { code: "validation", message: opened.message };
      return opened;
    }
    if (cmd === "theater_view") return boardAt(args.step, args.viewer);
    if (cmd === "get_setup") return snap;
    if (cmd === "list_cards") return [];
  });
});
afterEach(() => vi.useRealTimers());

const steps = () => invoke.mock.calls.filter(([c]) => c === "theater_view").map(([, a]) => (a as { step: number }).step);
const settle = (ms = 0) => act(() => vi.advanceTimersByTimeAsync(ms));

describe("the theater", () => {
  const open = async () => {
    vi.useFakeTimers();
    const onClose = vi.fn();
    render(<ReplayTheater source={{ type: "kept", file: "a.json" }} projectId="g" title="Kim vs Player 2" onClose={onClose} />);
    await settle();
    await settle();
    return onClose;
  };
  const press = async (name: string) => {
    fireEvent.click(screen.getByRole("button", { name }));
    await settle();
  };

  it("plays by itself to the end, and says who won", async () => {
    await open();
    expect(screen.getByText(/Turn 1 · Kim's turn/)).toBeInTheDocument();
    for (let i = 0; i < 6; i++) await settle(1300);
    expect(steps()).toEqual([0, 1, 2, 3, 4, 5, 6]);
    expect(screen.getByText("Player 2 won")).toBeInTheDocument();
    await settle(5000);
    expect(steps()).toHaveLength(7);
    await press("Play again");
    expect(steps().at(-1)).toBe(0);
    expect(screen.getByRole("button", { name: "Pause" })).toBeInTheDocument();
  });

  it("goes four times as fast at 4×", async () => {
    await open();
    await settle(700);
    expect(steps()).toEqual([0, 1]);
    await press("4 times speed");
    await settle(240);
    expect(steps()).toEqual([0, 1, 2]);
  });

  it("pauses, steps and jumps by turn", async () => {
    await open();
    await press("Pause");
    await settle(9000);
    expect(steps()).toEqual([0]);
    await press("One step forward");
    expect(screen.getByLabelText("What just happened")).toHaveTextContent("Move 1");
    await press("Next turn");
    await press("Next turn");
    await press("Previous turn");
    fireEvent.change(screen.getByRole("combobox", { name: "Go to turn" }), { target: { value: "2" } });
    await settle();
    fireEvent.keyDown(window, { key: "ArrowLeft" });
    await settle();
    expect(steps()).toEqual([0, 1, 3, 5, 3, 5, 4]);
    // Nothing that was skipped is told as if it just happened.
    expect(screen.getByLabelText("What just happened")).toHaveTextContent("");
  });

  it("shows the same moment from the other side, or with every hand", async () => {
    await open();
    await press("Pause");
    await press("Next turn");
    await press("Player 2");
    expect(invoke).toHaveBeenLastCalledWith("theater_view", { step: 3, viewer: { type: "player", player: 1 } });
    fireEvent.click(screen.getByRole("checkbox", { name: "Show every hand" }));
    await settle();
    expect(invoke).toHaveBeenLastCalledWith("theater_view", { step: 3, viewer: { type: "developer" } });
  });

  it("says why a replay cannot be shown, and closes with Escape once it is", async () => {
    opened = new Error("both need the same version");
    const onClose = await open();
    expect(screen.getByText(/both need the same version/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(onClose).toHaveBeenCalledOnce();
  });

  it("closes with Escape", async () => {
    const onClose = await open();
    fireEvent.keyDown(window, { key: "Escape" });
    expect(onClose).toHaveBeenCalledOnce();
  });
});

describe("the Player's replays", () => {
  const kept = { file: "a.json", gameVersion: "1.0.0", playedAt: "2026-12-23T10:00:00Z", players: ["Kim", ""], winners: [0], turns: 7, favorite: false };

  it("keeps, shares and deletes", async () => {
    const user = userEvent.setup();
    invoke.mockImplementation(async (cmd: string) => (cmd === "player_replays" ? [kept] : cmd === "share_replay" ? "/tmp/x.cfreplay" : undefined));
    render(<PlayerReplays gameId="g" />);
    const row = await screen.findByRole("listitem", { name: "Kim vs Player 2" });
    expect(row).toHaveTextContent("Kim won on turn 7");
    await user.click(within(row).getByRole("button", { name: "☆ Keep" }));
    expect(invoke).toHaveBeenCalledWith("favorite_replay", { file: "a.json", favorite: true });
    dialogs.saveReplay.mockResolvedValue("/tmp/x.cfreplay");
    await user.click(within(row).getByRole("button", { name: /with both hands/ }));
    expect(dialogs.saveReplay).toHaveBeenCalledWith("Kim vs Player 2, turn 7.cfreplay");
    expect(await screen.findByText(/same version of this game/)).toBeInTheDocument();
    await user.click(within(row).getByRole("button", { name: "Delete" }));
    expect(invoke).not.toHaveBeenCalledWith("delete_replay", expect.anything());
    await user.click(screen.getByRole("button", { name: "Delete replay" }));
    expect(invoke).toHaveBeenCalledWith("delete_replay", { file: "a.json" });
  });

  it("has a front end button only in games that keep them", () => {
    expect(actionAvailable({ type: "replays" }, snap)).toBe(false);
    expect(actionAvailable({ type: "replays" }, { ...snap, rules: { ...snap.rules, table: { replays: true } } })).toBe(true);
  });
});
