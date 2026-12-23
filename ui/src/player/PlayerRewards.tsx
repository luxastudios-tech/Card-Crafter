// Homebrew Player's "Achievements and quests" and "Looks" sections.
import { useCallback, useEffect, useState } from "react";
import { api, errorMessage } from "../api/client";
import type { Card, SetupSnapshot } from "../api/types";
import { Notice } from "../components/ui";
import { chosenTableLook, setChosenTableLook } from "../frontend/model";
import { GoalsView } from "../progression/GoalsView";
import { LooksView } from "../progression/LooksView";
import { newsMayHaveCome } from "../progression/NewsToasts";
import type { ProgressView } from "../progression/goalTypes";
import { playerApi, type PlayerDeck } from "./api";

export function PlayerRewards({ page, gameKey, onChange }: { page: "goals" | "looks"; /** Keys the player's table design. */ gameKey: string; onChange?: (p: ProgressView) => void }) {
  const [data, setData] = useState<{ snap: SetupSnapshot; cards: Map<string, Card>; progress: ProgressView; decks: PlayerDeck[] } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [table, setTable] = useState(() => chosenTableLook(gameKey) ?? "");
  const load = useCallback(async () => {
    try {
      const [snap, cards, progress, decks] = await Promise.all([api.getSetup(), api.listCards({}), playerApi.progress(), playerApi.decks()]);
      setData({ snap, cards: new Map(cards.map((c) => [c.id, c])), progress, decks });
      // Looking can finish a collection goal an update made easier.
      newsMayHaveCome();
    } catch (e) {
      setError(errorMessage(e));
    }
  }, []);
  useEffect(() => {
    void load();
  }, [load]);
  if (!data) return error ? <Notice kind="error">{error}</Notice> : <p className="muted">Loading…</p>;
  if (page === "goals") return <GoalsView {...data} />;
  return (
    <LooksView
      rules={data.snap.rules}
      progress={data.progress}
      decks={data.decks}
      onBuy={async (id) => {
        const progress = await playerApi.buyLook(id);
        setData({ ...data, progress });
        onChange?.(progress);
      }}
      onStyle={async (id, style) => {
        const saved = await playerApi.setDeckStyle(id, style);
        setData({ ...data, decks: data.decks.map((d) => (d.id === id ? saved : d)) });
      }}
      tableLook={table}
      onTableLook={(id) => {
        setChosenTableLook(gameKey, id || null);
        setTable(id);
      }}
    />
  );
}
