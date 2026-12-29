// The Player's Sealed & draft screen: the player's current event, stored by
// Homebrew Player, and matches against its rivals.
import { useCallback, useEffect, useState } from "react";
import { api, errorMessage } from "../api/client";
import type { Card, LimitedView, SetupSnapshot } from "../api/types";
import { Notice } from "../components/ui";
import { LimitedScreen } from "../limited/LimitedScreen";
import { playerApi } from "./api";
import { useNewMatch } from "./useNewMatch";

/** `onPlay`: a match against a rival started; show the table. */
export function PlayerLimited({ onPlay, playerName = "" }: { onPlay: () => void; playerName?: string }) {
  const { begin, question } = useNewMatch();
  const [snap, setSnap] = useState<SetupSnapshot | null>(null);
  const [cards, setCards] = useState<Card[]>([]);
  const [view, setView] = useState<LimitedView | null | undefined>(undefined);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      const [s, c, v] = await Promise.all([api.getSetup(), api.listCards({}), playerApi.limitedEvent()]);
      setSnap(s);
      setCards(c);
      setView(v);
    } catch (e) {
      setError(errorMessage(e));
    }
  }, []);
  useEffect(() => {
    void load();
  }, [load]);

  if (!snap || view === undefined) return <p className="muted">{error ?? "Loading…"}</p>;
  return (
    <>
      {question}
      {error && (
        <Notice kind="error" onDismiss={() => setError(null)}>
          {error}
        </Notice>
      )}
      <LimitedScreen
        snap={snap}
        cards={cards}
        view={view}
        onView={setView}
        backend={{
          start: (mode) => playerApi.limitedStart(mode),
          pick: (id) => playerApi.limitedPick(id),
          saveDeck: (cards, leaderId, auto) => playerApi.limitedSaveDeck(cards, leaderId, auto),
          end: () => playerApi.limitedEnd(),
          play: async (rival, level) => {
            if (!(await begin(() => playerApi.startLimitedMatch(rival, level, playerName)))) return;
            onPlay();
          },
        }}
      />
    </>
  );
}
