// Once a day a game with purchases asks its store about refunds. When one was
// refunded, its goods are gone, and the player is told why.
import { useEffect, useState } from "react";
import type { Card, SetupSnapshot } from "../api/types";
import { Modal } from "../components/ui";
import { itemName } from "../live/model";
import { sellsForMoney } from "../sales/paid";
import type { Purchase } from "../sales/types";
import { playerApi } from "./api";

export function UndoneSales({ snap, cards, onChange }: { snap: SetupSnapshot; cards: Map<string, Card>; onChange?: () => void }) {
  const [gone, setGone] = useState<Purchase[]>([]);
  const sells = sellsForMoney(snap.rules);
  useEffect(() => {
    // Offline or a store that is down: tomorrow is another day.
    if (sells) void playerApi.askAboutPurchases().then(setGone, () => undefined);
  }, [sells]);
  useEffect(() => {
    if (gone.length) onChange?.();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [gone]);
  if (!gone.length) return null;
  const name = (id: string) => {
    const i = snap.rules.campaigns?.shops?.flatMap((s) => (s.items ?? []).filter((x) => `${s.id}/${x.id}` === id))[0];
    return i ? itemName(snap.rules, i, (c) => cards.get(c)?.name) : "Something the game no longer sells";
  };
  return (
    <Modal title="A purchase was cancelled" onClose={() => setGone([])}>
      <p>The seller cancelled {gone.length === 1 ? "this purchase" : "these purchases"}, so what came with {gone.length === 1 ? "it" : "them"} was taken back:</p>
      <ul>
        {gone.map((p) => (
          <li key={p.order}>{name(p.item)}</li>
        ))}
      </ul>
      <p className="small muted">If you did not ask for a refund, write to the seller.</p>
      <div className="modal-actions">
        <button type="button" onClick={() => setGone([])}>
          Close
        </button>
      </div>
    </Modal>
  );
}
