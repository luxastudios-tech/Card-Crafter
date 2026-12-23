// Which screens hold work that is not saved yet, for things outside a screen
// that would reload it.
import { useEffect } from "react";

let screens = 0;

/** Says that this screen has unsaved work while `dirty`. */
export function useUnsaved(dirty: unknown): void {
  const on = Boolean(dirty);
  useEffect(() => {
    if (!on) return;
    screens += 1;
    return () => {
      screens -= 1;
    };
  }, [on]);
}

/** The same, for a screen that returns early before it knows. */
export function Unsaved({ when }: { when: unknown }): null {
  useUnsaved(when);
  return null;
}

export const hasUnsaved = () => screens > 0;
