// The Player's Statistics screen: the record kept for this game on this computer.
import { useCallback, useEffect, useState } from "react";
import { api, errorMessage } from "../api/client";
import type { Card, SetupSnapshot } from "../api/types";
import { Notice } from "../components/ui";
import { StatsView } from "../progression/StatsView";
import type { PlayerStats } from "../progression/types";
import { playerApi } from "./api";

export function PlayerStatsScreen() {
  const [data, setData] = useState<{ snap: SetupSnapshot; cards: Map<string, Card>; stats: PlayerStats } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const load = useCallback(async () => {
    try {
      const [snap, cards, stats] = await Promise.all([api.getSetup(), api.listCards({}), playerApi.stats()]);
      setData({ snap, cards: new Map(cards.map((c) => [c.id, c])), stats });
    } catch (e) {
      setError(errorMessage(e));
    }
  }, []);
  useEffect(() => {
    void load();
  }, [load]);
  return (
    <>
      {error && (
        <Notice kind="error" onDismiss={() => setError(null)}>
          {error}
        </Notice>
      )}
      {data ? (
        <StatsView
          {...data}
          onClear={async () => {
            try {
              await playerApi.clearStats();
              await load();
            } catch (e) {
              setError(errorMessage(e));
            }
          }}
        />
      ) : (
        !error && <p className="muted">Loading…</p>
      )}
    </>
  );
}
