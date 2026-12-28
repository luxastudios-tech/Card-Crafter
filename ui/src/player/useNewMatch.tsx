// Starting a match ends the one that is not over yet, so the player is asked
// first. Going back to the match that was left goes on with it, unasked.
import { useCallback, useState, type ReactNode } from "react";
import { api, isCoreError } from "../api/client";
import { ConfirmDialog } from "../components/ui";

/** `begin` starts a match; false: the player keeps the one they have. Render `question`. */
export function useNewMatch(): { begin: (start: () => Promise<unknown>) => Promise<boolean>; question: ReactNode } {
  const [answer, setAnswer] = useState<{ give: (yes: boolean) => void } | null>(null);
  const begin = useCallback(async (start: () => Promise<unknown>) => {
    try {
      await start();
      return true;
    } catch (e) {
      if (!isCoreError(e) || e.code !== "match_waiting") throw e;
    }
    const yes = await new Promise<boolean>((give) => setAnswer({ give }));
    setAnswer(null);
    if (!yes) return false;
    await api.discardSavedTableMatch();
    await start();
    return true;
  }, []);
  return {
    begin,
    question: answer && (
      <ConfirmDialog
        title="Start a new match?"
        message="You have a match that is not over yet. Starting a new one ends it."
        confirmLabel="End it and start"
        onConfirm={() => answer.give(true)}
        onCancel={() => answer.give(false)}
      />
    ),
  };
}
