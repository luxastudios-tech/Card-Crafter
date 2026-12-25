// Online play as Homebrew Player's own program has it (crates/cardforge-player,
// online.rs). The program keeps the connections and the match; a screen asks
// for its state whenever the program says that something changed.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import type { BenchView, MatchCommand, MatchView } from "../api/types";
import type { MatchConnection } from "../table/connection";
import type { InstallCheck } from "../player/api";

export interface GameTag {
  id: string;
  name: string;
  version: string;
  packageHash: string;
}

export interface LobbyInfo {
  /** The host's name. */
  host: string;
  game: GameTag;
  publisher: string;
  terms: { format?: string };
  fileSize: number;
}

/** A lobby on this network. */
export interface LanLobby {
  code: string;
  info: LobbyInfo;
}

export interface OnlineTable {
  change: number;
  phase: "joining" | "lobby" | "playing" | "finished" | "closed";
  seat: number;
  terms: { format?: string };
  players: (string | null)[];
  /** Seats without a connection to the host. */
  away: number[];
  /** This player has chosen a deck. */
  ready: boolean;
  reconnecting: boolean;
  version: number;
  toAct: number;
  view: MatchView | null;
  refused: string | null;
  refusals: number;
  /** After the match: whether the host played fair. */
  fair: boolean | null;
  unfairBecause: string | null;
  closed: { reason: string | null; message: string } | null;
}

export interface OnlineState {
  /** The invite code of the lobby this player hosts. */
  code: string | null;
  onLan: boolean;
  looking: boolean;
  lobbies: LanLobby[];
  /** Another number is another match. */
  number: number;
  table: OnlineTable | null;
}

/** What an invite code leads to, and whether this computer has that game. */
export interface Found {
  info: LobbyInfo;
  have: "same" | "other" | "missing";
  installed: string | null;
}

export const onlineApi = {
  state: () => invoke<OnlineState>("online_state"),
  host: (deckId: string, secondaryId: string | null, name: string, onLan: boolean) => invoke<void>("online_host", { deckId, secondaryId, name, onLan }),
  lookAround: () => invoke<void>("online_look_around"),
  stopLooking: () => invoke<void>("online_stop_looking"),
  find: (code: string) => invoke<Found>("online_find", { code }),
  /** Get the host's copy of the game; it is not installed yet. */
  fetch: (code: string) => invoke<{ path: string; check: InstallCheck }>("online_fetch", { code }),
  /** Install the game that was fetched. */
  install: () => invoke<string>("online_install"),
  join: (code: string, name: string) => invoke<void>("online_join", { code, name }),
  deck: (deckId: string, secondaryId: string | null) => invoke<void>("online_deck", { deckId, secondaryId }),
  command: (version: number, command: MatchCommand) => invoke<void>("online_command", { version, command }),
  leave: () => invoke<void>("online_leave"),
};

// ------------------------------------------------------------ what is known

let known: OnlineState | null = null;
const watchers = new Set<(s: OnlineState) => void>();
let asking: Promise<void> | null = null;
let again = false;

/** Ask the program; changes while it answers are asked for once more. */
function refresh(): Promise<void> {
  if (asking) {
    again = true;
    return asking;
  }
  asking = (async () => {
    do {
      again = false;
      const s = await onlineApi.state().catch(() => null);
      if (!s) continue;
      known = s;
      for (const w of [...watchers]) w(s);
    } while (again);
  })().finally(() => {
    asking = null;
  });
  return asking;
}

/** What the program has open online; null until it has answered. */
export function useOnline(): OnlineState | null {
  const [state, setState] = useState(known);
  useEffect(() => {
    watchers.add(setState);
    const off = listen("online-changed", () => void refresh()).catch(() => () => undefined);
    void refresh();
    return () => {
      watchers.delete(setState);
      void off.then((f) => f());
    };
  }, []);
  return state;
}

/** The table shows from the first hand to when the player leaves. */
export const onMatch = (s: OnlineState) => !!s.table?.view;

// --------------------------------------------------------------- the match

/** The host's view in the shape every match screen reads. Neither the seed nor the decks are ever sent. */
export function asBench(t: OnlineTable): BenchView {
  return { view: t.view!, seed: 0, decks: [], commands: t.version, toAct: t.toAct, ...(t.terms.format ? { format: t.terms.format } : {}), ...(t.refused ? { error: t.refused } : {}) };
}

const now = () => {
  if (!known?.table?.view) throw new Error("There is no online match.");
  return asBench(known.table);
};

/** Wait until the host answered, so that buttons stay off that long. */
function answered(before: number): Promise<void> {
  return new Promise((done) => {
    const finish = () => {
      clearTimeout(timer);
      watchers.delete(look);
      done();
    };
    const look = (s: OnlineState) => {
      if ((s.table?.change ?? -1) !== before) finish();
    };
    // Without an answer the player may try again; the screen says why.
    const timer = setTimeout(finish, 4000);
    watchers.add(look);
    if (known) look(known);
  });
}

const never = () => Promise.reject(new Error("That is not possible in an online match."));

export const onlineConnection: MatchConnection = {
  start: never,
  restart: never,
  aiStep: never,
  view: () => Promise.resolve(known?.table?.view ? asBench(known.table) : null),
  send: async (_player, command, _viewer, version) => {
    const before = known?.table?.change ?? 0;
    await onlineApi.command(version ?? known?.table?.version ?? 0, command);
    await answered(before);
    return now();
  },
  end: () => onlineApi.leave(),
};
