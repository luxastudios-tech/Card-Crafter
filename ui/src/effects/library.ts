// The effect library (built-in and Lua effects) shared by every editor.
// Loaded once per open project and reloaded on request.
import { useEffect, useState } from "react";
import { api, errorMessage } from "../api/client";
import type { EffectKindName, LibraryEffect } from "../api/types";
import { useOptionalApp } from "../state/AppContext";

let cache: { key: string; promise: Promise<LibraryEffect[]> } | null = null;
const listeners = new Set<() => void>();

function load(key: string): Promise<LibraryEffect[]> {
  if (!cache || cache.key !== key) cache = { key, promise: Promise.resolve().then(() => api.effectLibrary()).then((l) => l ?? []) };
  return cache.promise;
}

/** Forget the loaded library (after installing, copying or reloading effects). */
export function reloadEffectLibrary() {
  cache = null;
  listeners.forEach((l) => l());
}

export interface EffectLibraryState {
  effects: LibraryEffect[];
  loading: boolean;
  error: string | null;
}

export function useEffectLibrary(): EffectLibraryState {
  const app = useOptionalApp();
  const key = app?.project?.summary.id ?? "none";
  const [state, setState] = useState<EffectLibraryState>({ effects: [], loading: true, error: null });
  const [tick, setTick] = useState(0);
  useEffect(() => {
    const l = () => setTick((t) => t + 1);
    listeners.add(l);
    return () => {
      listeners.delete(l);
    };
  }, []);
  useEffect(() => {
    let live = true;
    load(key)
      .then((effects) => live && setState({ effects, loading: false, error: null }))
      .catch((e) => {
        if (cache?.key === key) cache = null;
        if (live) setState({ effects: [], loading: false, error: errorMessage(e) });
      });
    return () => {
      live = false;
    };
  }, [key, tick]);
  return state;
}

export function effectsOfKind(list: LibraryEffect[], kind: EffectKindName): LibraryEffect[] {
  return list.filter((e) => e.kind === kind);
}

export const SOURCE_LABELS: Record<LibraryEffect["source"], string> = {
  builtin: "Built-in",
  official: "Official",
  project: "In this project",
  custom: "Installed",
};
