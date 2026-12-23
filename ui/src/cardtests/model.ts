// Card tests: moves recorded once, played again after every change to the
// game (`engine::card_tests` in the core). The latest results are kept here,
// shared by the sidebar, the notice and the Card tests screen.
import { useSyncExternalStore } from "react";
import { call, errorMessage } from "../api/client";
import type { BenchView, Viewer } from "../api/types";

export interface CardTestResult {
  file: string;
  name: string;
  savedAt: string;
  /** How many moves it plays. */
  commands: number;
  /** Ids of the cards its moves play or use. */
  cards: string[];
  status: "same" | "different" | "stopped" | "cannotStart";
  /** What is different, in words. */
  messages: string[];
}

export const cardTestApi = {
  /** Record moves `from` to `to` (null: all) of the test bench's match. */
  save: (name: string, from: number, to: number | null) => call<string>("save_card_test", { place: "bench", name, from, to }),
  run: (file: string | null) => call<CardTestResult[]>("run_card_tests", { file }),
  accept: (file: string) => call<void>("accept_card_test", { file }),
  rename: (file: string, name: string) => call<void>("rename_card_test", { file, name }),
  remove: (file: string) => call<void>("delete_card_test", { file }),
  open: (file: string, viewer: Viewer) => call<BenchView>("open_card_test", { file, viewer }),
};

export const failing = (r: CardTestResult) => r.status !== "same";

export interface CardTestState {
  /** Null until the tests ran once in this project. */
  results: CardTestResult[] | null;
  running: boolean;
  error: string | null;
  /** Tests that still passed in the run before the latest change. */
  broken: CardTestResult[];
}

const START: CardTestState = { results: null, running: false, error: null, broken: [] };
let state = START;
const listeners = new Set<() => void>();
const set = (patch: Partial<CardTestState>) => {
  state = { ...state, ...patch };
  for (const fn of [...listeners]) fn();
};

/** Counts runs, so that only the latest one's answer is shown. */
let latest = 0;

/** Play every test of the project and keep the results. */
export async function runCardTests(): Promise<void> {
  const mine = ++latest;
  set({ running: true });
  try {
    const results = await cardTestApi.run(null);
    if (mine !== latest) return;
    const passed = new Set((state.results ?? []).filter((r) => !failing(r)).map((r) => r.file));
    const known = new Set(state.broken.map((r) => r.file));
    set({ results, running: false, error: null, broken: results.filter((r) => failing(r) && (passed.has(r.file) || known.has(r.file))) });
  } catch (e) {
    if (mine === latest) set({ running: false, error: errorMessage(e) });
  }
}

let project: string | null = null;
/** Forget the results of another project: this one's tests have not run yet. */
export function showCardTestsOf(id: string | null): void {
  if (id === project) return;
  project = id;
  latest++;
  set(START);
}
export const dismissBroken = () => set({ broken: [] });

export function useCardTests(): CardTestState {
  return useSyncExternalStore(
    (fn) => {
      listeners.add(fn);
      return () => {
        listeners.delete(fn);
      };
    },
    () => state,
  );
}

const AUTO = "card-tests-auto";
/** Whether tests run by themselves after a change (on unless turned off on this device). */
export function autoRun(): boolean {
  try {
    return localStorage.getItem(AUTO) !== "off";
  } catch {
    return true;
  }
}
export function setAutoRun(on: boolean): void {
  try {
    localStorage.setItem(AUTO, on ? "on" : "off");
  } catch {
    /* storage unavailable: tests keep running by themselves */
  }
}
