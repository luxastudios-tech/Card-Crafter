import { useCallback } from "react";
import { api } from "../api/client";
import type { GuideSettings } from "../api/types";
import { useApp } from "../state/AppContext";
import { GUIDE_STEPS } from "./steps";

const NEW: GuideSettings = { status: "new", step: 0 };

/** The guide's saved state and the ways to change it. Saved in the app settings (config.json), not in a project. */
export function useGuide() {
  const { config, setConfig } = useApp();
  const guide = config?.ui.guide ?? NEW;
  const step = Math.max(0, Math.min(guide.step, GUIDE_STEPS.length - 1));

  const save = useCallback(
    async (next: GuideSettings) => {
      if (!config) return;
      // Show the change at once; saving is best effort, since the guide must never block the app.
      setConfig({ ...config, ui: { ...config.ui, guide: next } });
      try {
        setConfig(await api.updateSettings({ guide: next }));
      } catch {
        /* keep the local state; it is saved with the next settings change */
      }
    },
    [config, setConfig],
  );

  return {
    status: guide.status,
    step,
    /** Open the guide at a step (the saved one by default). */
    open: (at: number = step) => save({ status: "active", step: at }),
    goTo: (at: number) => save({ status: "active", step: Math.max(0, Math.min(at, GUIDE_STEPS.length - 1)) }),
    /** Put the guide away. Remembers the step so it can be resumed. */
    skip: () => save({ status: "skipped", step }),
    finish: () => save({ status: "finished", step: 0 }),
  };
}
