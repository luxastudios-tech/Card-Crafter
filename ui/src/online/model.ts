// Online play as Homebrew Player's own program has it (crates/cardforge-player,
// online.rs). The program keeps the connections and the match; a screen asks
// for its state whenever the program says that something changed.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import type { BenchView, MatchCommand, MatchView, PlayerProfile } from "../api/types";
import type { MatchConnection } from "../table/connection";
import type { InstallCheck } from "../player/api";

export interface GameTag {
  id: string;
  name: string;
  version: string;
  packageHash: string;
}

/** Seconds: for each turn and each answer in between, or for the whole match. */
export type TimeLimit = { kind: "turn"; turn: number; response: number } | { kind: "match"; total: number };

export interface Terms {
  format?: string;
  timeLimit?: TimeLimit;
  /** Seconds a player who dropped out has to come back. */
  wait?: number;
}

/** Who introduces two computers that are not on one network. */
export type Relay = { kind: "public" } | { kind: "own"; url: string } | { kind: "off" };

/** How a player looks to the others, by ids of the game both have. */
export type Face = Pick<PlayerProfile, "avatarAssetId" | "avatarCardId" | "outlineId">;

/** Whether there is anything to show besides the name. */
export const hasFace = (f: Face | undefined): f is Face => !!(f?.avatarAssetId || f?.avatarCardId || f?.outlineId);

/** An unfinished match of the open game. */
export interface SavedMatch {
  hosting: boolean;
  opponent: string;
  version: string;
  /** Seconds since 1970. */
  began: number;
}

export interface LobbyInfo {
  /** The host's name. */
  host: string;
  game: GameTag;
  publisher: string;
  terms: Terms;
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
  terms: Terms;
  players: (string | null)[];
  /** How they look, by seat; missing for players with an older app. */
  faces: Face[];
  /** Seats without a connection to the host. */
  away: number[];
  /** While someone is away: milliseconds until this player may claim the win. */
  claimIn: number | null;
  /** With a time limit: milliseconds left for every player, and whose time runs. */
  timeLeft: number[];
  timeRuns: number[];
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
  /** The host gave up for a player who was gone or out of time. */
  endedBy: "away" | "time" | null;
  closed: { reason: string | null; message: string } | null;
}

export interface OnlineState {
  /** The invite code of the lobby this player hosts. */
  code: string | null;
  /** From where players can join it. */
  reach: "network" | "connecting" | "internet" | "noRelay" | null;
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
  host: (deckId: string, secondaryId: string | null, lobby: { name: string; onLan: boolean; timeLimit: TimeLimit | null; wait: number }) =>
    invoke<void>("online_host", { deckId, secondaryId, lobby }),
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
  saved: () => invoke<SavedMatch | null>("online_saved"),
  /** Go on with it; the code is a newer one of the same match. */
  resume: (code: string | null) => invoke<void>("online_resume", { code }),
  forget: () => invoke<void>("online_forget"),
  claim: () => invoke<void>("online_claim"),
  relay: () => invoke<Relay>("online_relay"),
  setRelay: (relay: Relay) => invoke<Relay>("online_set_relay", { relay }),
};

const minutes = (seconds: number) => (seconds % 60 ? `${seconds} seconds` : seconds === 60 ? "1 minute" : `${seconds / 60} minutes`);

export const waitText = (t: Terms) => minutes(t.wait ?? 180);

export const limitText = (l: TimeLimit | undefined) =>
  !l ? "No time limit" : l.kind === "match" ? `${minutes(l.total)} each for the whole match` : `${minutes(l.turn)} a turn, ${minutes(l.response)} to answer`;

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
