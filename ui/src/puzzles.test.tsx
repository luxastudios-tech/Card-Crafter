import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { MemoryRouter } from "react-router-dom";
import { beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", async (orig) => ({ ...(await orig<object>()), invoke }));

import type { SetupSnapshot } from "./api/types";
import { actionAvailable } from "./frontend/model";
import { PlayerPuzzles, playerPuzzleHost } from "./player/PlayerPuzzles";
import { PuzzleBar } from "./puzzles/PuzzleBar";
import { PuzzleSection } from "./puzzles/PuzzleSection";
import type { PuzzleHost, PuzzleView } from "./puzzles/model";
import { tidy, type ScenarioData } from "./scenarios/model";

let answers: Record<string, unknown>;
beforeEach(() => {
  answers = {};
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string) => answers[cmd]);
});

const list = [
  { id: "a", name: "First", text: "Two bolts.", solved: true, open: true },
  { id: "b", name: "Second", solved: false, open: true },
  { id: "c", name: "Third", text: "Secret.", solved: false, open: false },
];

describe("a scenario as a puzzle", () => {
  it("is kept without a hint, and left out when it is none", () => {
    expect(tidy({ turn: 1, activePlayer: 0, puzzle: {} }).puzzle).toEqual({});
    expect(tidy({ turn: 1, activePlayer: 0, puzzle: { hint: "", order: 2 } }).puzzle).toEqual({ order: 2 });
    expect("puzzle" in tidy({ turn: 1, activePlayer: 0 })).toBe(false);
  });

  function Editor({ start, save }: { start: ScenarioData; save: () => Promise<boolean> }) {
    const [data, setData] = useState(start);
    return (
      <MemoryRouter>
        <PuzzleSection id="a" data={data} savedAs={data} readOnly={false} ready save={save} onChange={setData} />
        <output>{JSON.stringify(data)}</output>
      </MemoryRouter>
    );
  }

  it("drops saved decks when it is made one, and shows the solution found", async () => {
    const user = userEvent.setup();
    answers = { puzzle_statuses: [{ id: "a", name: "A", state: "unchecked" }], check_puzzle: { verdict: "solved", moves: ["Player 1 plays Bolt"], luck: true, tried: 3 } };
    const save = vi.fn().mockResolvedValue(true);
    render(<Editor start={{ turn: 1, activePlayer: 0, players: [{ deckId: "d" }] }} save={save} />);
    await user.click(screen.getByRole("checkbox"));
    expect(JSON.parse(screen.getByRole("status").textContent!).players).toEqual([{}]);
    expect(await screen.findByText("Not checked yet")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Watch the solution" })).not.toBeInTheDocument();
    answers.puzzle_statuses = [{ id: "a", name: "A", state: "solvable" }];
    await user.click(screen.getByRole("button", { name: "Check it can be solved" }));
    expect(save).toHaveBeenCalled();
    expect(within(await screen.findByRole("list", { name: "Solution" })).getByText("Player 1 plays Bolt")).toBeInTheDocument();
    expect(screen.getByText(/goes through a random result/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Watch the solution" })).toBeInTheDocument();
  });

  it("says what to do when no way was found, and does not check what could not be saved", async () => {
    const user = userEvent.setup();
    answers = { puzzle_statuses: [{ id: "a", name: "A", state: "unchecked" }], check_puzzle: { verdict: "noSolution", moves: [], luck: false, tried: 1200 } };
    const save = vi.fn().mockResolvedValueOnce(false).mockResolvedValue(true);
    render(<Editor start={{ turn: 1, activePlayer: 0, puzzle: {} }} save={save} />);
    const check = screen.getByRole("button", { name: "Check it can be solved" });
    await user.click(check);
    expect(invoke).not.toHaveBeenCalledWith("check_puzzle", expect.anything());
    await user.click(check);
    expect(await screen.findByText(/found no way to win this turn.*press Play it, win, and keep your moves/)).toBeInTheDocument();
  });
});

describe("the puzzle bar", () => {
  const puzzle: PuzzleView = { id: "a", name: "First", text: "Two bolts.", hint: "Burn.", player: 0, state: "playing" };
  const bar = (p: Partial<PuzzleView>, host: Partial<PuzzleHost> = {}, onStart = vi.fn()) => <PuzzleBar puzzle={{ ...puzzle, ...p }} host={{ start: vi.fn(), leave: vi.fn(), leaveLabel: "All puzzles", ...host }} busy={false} onStart={onStart} />;

  it("shows the hint only when asked", async () => {
    render(bar({}));
    expect(screen.getByText("Two bolts.")).toBeInTheDocument();
    expect(screen.queryByText("Burn.")).not.toBeInTheDocument();
    await userEvent.setup().click(screen.getByRole("button", { name: "Show a hint" }));
    expect(screen.getByText("Burn.")).toBeInTheDocument();
  });

  it("remembers a solved puzzle once and offers the next one", async () => {
    const onStart = vi.fn();
    answers = { puzzle_solved: true, player_puzzles: list };
    const host = playerPuzzleHost("Kim", vi.fn());
    const { rerender } = render(bar({}, host, onStart));
    expect(invoke).not.toHaveBeenCalled();
    rerender(bar({ state: "solved" }, host, onStart));
    await userEvent.setup().click(await screen.findByRole("button", { name: "Next puzzle" }));
    expect(onStart).toHaveBeenCalledWith("b");
    expect(invoke.mock.calls.filter(([c]) => c === "puzzle_solved")).toHaveLength(1);
  });

  it("offers another try after the turn, and creators to keep their solution", async () => {
    const keep = vi.fn().mockResolvedValue(undefined);
    const { rerender } = render(bar({ state: "failed" }, { keep }));
    expect(screen.getByRole("button", { name: "Try again" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Use this as the solution" })).not.toBeInTheDocument();
    rerender(bar({ state: "solved" }, { keep }));
    await userEvent.setup().click(screen.getByRole("button", { name: "Use this as the solution" }));
    expect(await screen.findByText(/counts as solvable/)).toBeInTheDocument();
  });
});

describe("puzzles in Homebrew Player", () => {
  it("opens them in order and keeps what is locked to itself", async () => {
    const onPlay = vi.fn();
    answers = { player_puzzles: list };
    render(<PlayerPuzzles playerName="Kim" onPlay={onPlay} />);
    const rows = within(await screen.findByRole("list", { name: "Puzzles" })).getAllByRole("listitem");
    expect(screen.getByText(/1 of 3 solved/)).toBeInTheDocument();
    expect(within(rows[2]).getByRole("button")).toBeDisabled();
    expect(rows[2]).not.toHaveTextContent("Secret.");
    await userEvent.setup().click(within(rows[1]).getByRole("button", { name: "Play" }));
    await waitFor(() => expect(onPlay).toHaveBeenCalled());
    expect(invoke).toHaveBeenCalledWith("start_puzzle", { id: "b", playerName: "Kim" });
  });

  it("shows a menu button for puzzles only in a game that has them", () => {
    const snap = (data: object) => ({ rules: {}, scenarios: [{ id: "a", name: "A", data }] }) as unknown as SetupSnapshot;
    expect(actionAvailable({ type: "puzzles" }, snap({ puzzle: {} }))).toBe(true);
    expect(actionAvailable({ type: "puzzles" }, snap({}))).toBe(false);
  });
});
