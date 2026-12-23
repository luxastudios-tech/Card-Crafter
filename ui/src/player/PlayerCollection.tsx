// The player's collection, for games with binders that have neither card
// packs (whose screen shows it) nor a front end of their own.
import { useEffect, useState } from "react";
import { api, errorMessage } from "../api/client";
import type { Card, CardOwnership, SetupSnapshot } from "../api/types";
import { cardsCanBeLocked } from "../campaigns/model";
import { CollectionView } from "../frontend/CollectionView";
import { playerApi } from "./api";

export function PlayerCollection() {
  const [data, setData] = useState<{ snap: SetupSnapshot; cards: Map<string, Card>; ownership: CardOwnership[] | null } | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    void (async () => {
      try {
        const [snap, cards] = await Promise.all([api.getSetup(), api.listCards({})]);
        const status = cardsCanBeLocked(snap.rules) ? await playerApi.packStatus() : null;
        setData({ snap, cards: new Map(cards.map((c) => [c.id, c])), ownership: status && status.cards });
      } catch (e) {
        setError(errorMessage(e));
      }
    })();
  }, []);
  if (!data) return <p className="muted">{error ?? "Loading…"}</p>;
  return <CollectionView snap={data.snap} cards={data.cards} ownership={data.ownership} options={data.snap.rules.frontEnd?.collection} />;
}
