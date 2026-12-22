// Calls and small stored choices for the tools around a running match: the
// coach and playtest notes, on the test bench or at the game table.
import { useState } from "react";
import { call } from "../api/client";
import type { BenchView, MatchCommand, Viewer } from "../api/types";

/** Given to the test bench when another screen opened a match on it. */
export interface BenchArrival {
  /** Look back at this step first (left out: the latest). */
  step?: number;
  /** Why the match does not go as it was recorded. */
  message?: string;
}

/** Which running match a call is about. */
export type MatchPlace = "bench" | "table";

/** A suggested move (`engine::coach`). */
export interface CoachTip {
  player: number;
  /** The match's version the command is good for. */
  version: number;
  command: MatchCommand;
  text: string;
  reason: string;
  cards: number[];
}

/** What happened in a finished match (`engine::recap`). */
export interface Recap {
  players: string[];
  winners: number[];
  reason: string;
  turns: number;
  /** How each resource went, those that decide the match first. */
  charts: ResourceChart[];
  turning: { fromTurn: number; toTurn: number; text: string } | null;
  timeline: RecapTurn[];
  /** Cards that did the most, best first. */
  cards: { cardId: string; name: string; player: number; text: string }[];
}
export interface ResourceChart {
  id: string;
  name: string;
  decides: boolean;
  /** Per player: the amount at the start, then at the end of each turn. */
  players: number[][];
}
export interface RecapTurn {
  turn: number;
  player: number;
  /** The step of the match at the end of this turn. */
  step: number;
  lines: string[];
}

export const matchApi = {
  /** Only for a match that is over. */
  recap: (place: MatchPlace) => call<Recap>("match_recap", { place }),
  /** Null: that player has nothing to decide now. */
  coach: (place: MatchPlace, player: number) => call<CoachTip | null>("coach_match", { place, player }),
  /** `step`: the moment to pin it to. `at`: the step the bench is looking back at, if it is. */
  addNote: (place: MatchPlace, step: number, text: string, name: string, at: number | null, viewer: Viewer) => call<BenchView>("add_match_note", { place, step, text, name, at, viewer }),
  /** No text removes the note. */
  editNote: (place: MatchPlace, id: number, text: string | null, at: number | null, viewer: Viewer) => call<BenchView>("edit_match_note", { place, id, text, at, viewer }),
};

// ------------------------------------------------------------ help on the table

/** Kinds of help drawn on the table. Each viewer turns them on or off for this device. */
export interface TableHelp {
  /** Arrows from attackers and abilities to what they target. */
  arrows: boolean;
  /** Mark the cards that can be played or used right now. */
  playable: boolean;
  /** Keywords and changed numbers explained beside a card pointed at. */
  explain: boolean;
}

const KEYS: Record<keyof TableHelp, string> = { arrows: "table-arrows", playable: "table-playable", explain: "table-explain" };

function stored(key: string): boolean {
  try {
    return localStorage.getItem(key) !== "off";
  } catch {
    return true;
  }
}

/** The viewer's help switches (all on unless turned off), and a way to change one. */
export function useTableHelp(): [TableHelp, (kind: keyof TableHelp, on: boolean) => void] {
  const [help, setHelp] = useState<TableHelp>(() => ({ arrows: stored(KEYS.arrows), playable: stored(KEYS.playable), explain: stored(KEYS.explain) }));
  const set = (kind: keyof TableHelp, on: boolean) => {
    try {
      localStorage.setItem(KEYS[kind], on ? "on" : "off");
    } catch {
      /* storage unavailable: the choice lasts for this screen only */
    }
    setHelp((h) => ({ ...h, [kind]: on }));
  };
  return [help, set];
}
