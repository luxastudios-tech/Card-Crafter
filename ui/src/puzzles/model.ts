// Puzzles: scenarios a player solves by winning before the turn ends
// (`engine::puzzle` in the core).
import { call } from "../api/client";
import type { BenchView, SetupSnapshot, Viewer } from "../api/types";
import type { ScenarioData } from "../scenarios/model";

/** What makes a scenario a puzzle. */
export interface PuzzleData {
  hint?: string;
  /** Written by an export; kept as it is. */
  order?: number;
}

/** The puzzle being played, as part of a match's view. */
export interface PuzzleView {
  id: string;
  name: string;
  /** What the creator wrote for the player to read. */
  text?: string;
  hint?: string;
  /** The player who solves it. */
  player: number;
  state: "playing" | "solved" | "failed";
}

export interface PuzzleStatus {
  id: string;
  name: string;
  state: "solvable" | "unchecked" | "broken";
}

export interface PuzzleCheck {
  verdict: "solved" | "noSolution" | "gaveUp";
  /** The solution, move by move. */
  moves: string[];
  /** It goes through a random result the player cannot foresee. */
  luck: boolean;
  /** Positions looked at. */
  tried: number;
}

export const puzzleApi = {
  statuses: () => call<PuzzleStatus[]>("puzzle_statuses"),
  check: (id: string) => call<PuzzleCheck>("check_puzzle", { id }),
  start: (id: string) => call<BenchView>("start_puzzle", { id }),
  keepSolution: () => call<void>("keep_puzzle_solution"),
  openSolution: (id: string, viewer: Viewer) => call<BenchView>("open_puzzle_solution", { id, viewer }),
};

export const hasPuzzles = (snap: Pick<SetupSnapshot, "scenarios">) => (snap.scenarios ?? []).some((s) => !!(s.data as ScenarioData).puzzle);

export const STATE_TEXT: Record<PuzzleStatus["state"], string> = {
  solvable: "Can be solved",
  unchecked: "Not checked yet",
  broken: "Solution no longer works",
};

/** What the game table does around a puzzle: Homebrew and Homebrew Player each have one. */
export interface PuzzleHost {
  start(id: string): Promise<BenchView>;
  /** The puzzle was solved: remember it, and say which one comes next. */
  solved?(id: string): Promise<{ next: string | null }>;
  /** Keep the moves just played as the solution (creators). */
  keep?(): Promise<void>;
  /** Back to where puzzles are picked. */
  leave(id: string): void;
  leaveLabel: string;
}
