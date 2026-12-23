// The replay theater's calls and its pace (`engine::theater` in the core).
import { call } from "../api/client";
import type { BenchView, MatchLogLine, Viewer } from "../api/types";
import type { MatchPlace } from "../table/matchTools";
import { shownInLog } from "../vfx/useTableVisuals";

export interface TurnStart {
  turn: number;
  player: number;
  /** The first step that shows this turn. */
  step: number;
}

export interface TheaterInfo {
  /** The last step; step 0 is the board before the first move. */
  steps: number;
  turns: TurnStart[];
  /** Names typed for the seats; empty where there was none. */
  players: string[];
  /** Missing: the match was not played to the end. */
  winners?: number[];
  /** Why the match does not go as it was recorded. */
  changed?: string;
}

/** What to watch: Homebrew's own matches and replays, or a replay in Homebrew Player. */
export type TheaterSource = { type: "match"; place: MatchPlace } | { type: "replay"; file: string } | { type: "kept"; file: string } | { type: "shared"; path: string };

export const theaterApi = {
  open: (source: TheaterSource) => call<TheaterInfo>("open_theater", { source }),
  view: (step: number, viewer: Viewer) => call<BenchView>("theater_view", { step, viewer }),
  close: () => call<void>("close_theater"),
};

export const SPEEDS = [0.5, 1, 2, 4] as const;

/** The lines a step added to the log, as the log shows them. */
export function newLines(log: MatchLogLine[], after: number): MatchLogLine[] {
  return log.filter((l) => l.seq > after && shownInLog(l));
}

/** How long a step stays on the table at normal speed, by how much there is to read. */
export function stepTime(lines: number): number {
  return lines === 0 ? 300 : 900 + Math.min(lines - 1, 4) * 350;
}

/** The turn shown at `step`: its place in `turns`, or -1 before the first one. */
export function turnAt(turns: TurnStart[], step: number): number {
  let at = -1;
  while (at + 1 < turns.length && turns[at + 1].step <= step) at++;
  return at;
}

/** Where "previous turn" goes: the start of this turn, or of the one before it when already there. */
export function previousTurn(turns: TurnStart[], step: number): number {
  const at = turnAt(turns, step);
  if (at < 0) return 0;
  return turns[at].step < step ? turns[at].step : (turns[at - 1]?.step ?? 0);
}

export function nextTurn(turns: TurnStart[], step: number, steps: number): number {
  return turns[turnAt(turns, step) + 1]?.step ?? steps;
}
