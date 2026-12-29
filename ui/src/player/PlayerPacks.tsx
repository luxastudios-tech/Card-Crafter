// The Player's Packs screen: the game's card packs to open, and the
// player's collection, stored by Homebrew Player.
import { useCallback, useEffect, useState } from "react";
import { api, errorMessage } from "../api/client";
import type { Card, SetupSnapshot } from "../api/types";
import { Notice } from "../components/ui";
import { useHubMaybe } from "../hub/HubPage";
import { PacksScreen } from "../packs/PacksScreen";
import { newsMayHaveCome } from "../progression/NewsToasts";
import { playerApi, type PackStatus } from "./api";

/** `onChange`: the collection changed (a pack was opened, a card made). */
export function PlayerPacks({ onChange, only }: { onChange?: (s: PackStatus) => void; /** Only these packs. */ only?: string[] } = {}) {
  const [snap, setSnap] = useState<SetupSnapshot | null>(null);
  const [cards, setCards] = useState<Card[]>([]);
  const [status, setStatus] = useState<PackStatus | null>(null);
  const [error, setError] = useState<string | null>(null);
  const hub = useHubMaybe();

  const load = useCallback(async () => {
    try {
      const [s, c, st] = await Promise.all([api.getSetup(), api.listCards({}), playerApi.packStatus()]);
      setSnap(s);
      setCards(c);
      setStatus(st);
    } catch (e) {
      setError(errorMessage(e));
    }
  }, []);
  useEffect(() => {
    void load();
  }, [load]);

  if (!snap || !status) return <p className="muted">{error ?? "Loading…"}</p>;
  return (
    <>
      {error && (
        <Notice kind="error" onDismiss={() => setError(null)}>
          {error}
        </Notice>
      )}
      <PacksScreen
        snap={snap}
        cards={cards}
        status={status}
        only={only}
        craftOnly={hub?.pageAt === "craft"}
        openPacks={async (packId, count, pay) => {
          const o = await playerApi.openPack(packId, count, pay);
          setStatus(o.status);
          onChange?.(o.status);
          newsMayHaveCome();
          return o;
        }}
        craft={async (action) => {
          const r = await playerApi.craft(action);
          setStatus(r.status);
          onChange?.(r.status);
          newsMayHaveCome();
          return r;
        }}
        buyDeck={async (deckId) => {
          const r = await playerApi.buyDeck(deckId);
          setStatus(r.status);
          onChange?.(r.status);
          newsMayHaveCome();
          return r;
        }}
      />
    </>
  );
}
