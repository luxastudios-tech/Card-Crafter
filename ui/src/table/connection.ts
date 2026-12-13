// One way for a screen to talk to a match, whoever runs it. The local table
// and the test bench each have one; online play (Phase 8) adds a third that
// talks to a server. A screen only sends commands and receives views (with
// their events in the log, and any refusal in `error`); it never reads match
// state any other way.
import { api } from "../api/client";
import type { BenchSetup, BenchView, MatchCommand, Viewer } from "../api/types";

export interface MatchConnection {
  start(setup: BenchSetup, viewer: Viewer): Promise<BenchView>;
  /** The current view, or null when no match is running. */
  view(viewer: Viewer): Promise<BenchView | null>;
  /** Send a command for `player`, chosen on the view numbered `version`. */
  send(player: number, command: MatchCommand, viewer: Viewer, version?: number): Promise<BenchView>;
  restart(viewer: Viewer): Promise<BenchView>;
  end(): Promise<void>;
  /** Let the computer make its next move (when a computer seat must act). */
  aiStep(viewer: Viewer): Promise<BenchView>;
}

/** The game table's local match (hotseat or developer testing). */
export const tableConnection: MatchConnection = {
  start: (setup, viewer) => api.startTableMatch(setup, viewer),
  view: (viewer) => api.tableMatchView(viewer),
  send: (player, command, viewer, version) => api.tableMatchCommand(player, command, viewer, version),
  restart: (viewer) => api.restartTableMatch(viewer),
  end: () => api.endTableMatch(),
  aiStep: (viewer) => api.tableAiStep(viewer),
};

/** The test bench's developer match. */
export const benchConnection: MatchConnection = {
  start: (setup, viewer) => api.startTestMatch(setup, viewer),
  view: (viewer) => api.testMatchView(viewer),
  send: (player, command, viewer) => api.testMatchCommand(player, command, viewer),
  restart: (viewer) => api.restartTestMatch(viewer),
  end: () => api.endTestMatch(),
  aiStep: (viewer) => api.testMatchAiStep(viewer),
};
