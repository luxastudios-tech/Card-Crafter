// Moving cards to the trash: before they go, CardForge lists the decks that
// hold them and anything else that names them (a token an ability creates,
// a leader's starting cards), and offers to take them out of the decks.

import { useEffect, useState } from "react";
import { api, errorMessage } from "../api/client";
import type { TrashImpact } from "../api/types";
import { Modal } from "../components/ui";

export function TrashCardsDialog({ ids, title, onCancel, onDone }: { ids: string[]; title: string; onCancel: () => void; onDone: (trashed: number, decksFixed: number) => void }) {
  const [impact, setImpact] = useState<TrashImpact | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const key = ids.join(",");
  useEffect(() => {
    let live = true;
    api
      .cardTrashImpact(key ? key.split(",") : [])
      .then((i) => live && setImpact(i))
      // Without the check the cards can still be trashed as before.
      .catch(() => live && setImpact({ decks: [], uses: [] }));
    return () => {
      live = false;
    };
  }, [key]);
  const go = async (fixDecks: boolean) => {
    setBusy(true);
    try {
      const fixed = fixDecks ? await api.removeCardsFromDecks(ids) : 0;
      const n = await api.trashCards(ids);
      onDone(n, fixed);
    } catch (e) {
      setError(errorMessage(e));
      setBusy(false);
    }
  };
  const decks = impact?.decks ?? [];
  const uses = impact?.uses ?? [];
  return (
    <Modal title={title} onClose={onCancel}>
      <div className="modal-body">
        <p>You can restore {ids.length === 1 ? "it" : "them"} from the trash later.</p>
        {!impact && <p className="muted small">Checking where {ids.length === 1 ? "it is" : "they are"} used…</p>}
        {decks.length > 0 && (
          <>
            <p>
              <strong>Used in {new Set(decks.map((d) => d.deckId)).size === 1 ? "a deck" : "decks"}:</strong>
            </p>
            <ul className="small" aria-label="Decks using these cards">
              {decks.map((d) => (
                <li key={`${d.deckId}:${d.cardId}`}>
                  {d.deckName}: {d.cardName}
                  {d.copies > 0 ? ` (${d.copies} ${d.copies === 1 ? "copy" : "copies"})` : ""}
                  {d.leader ? " (leader)" : ""}
                </li>
              ))}
            </ul>
          </>
        )}
        {uses.length > 0 && (
          <>
            <p>
              <strong>Named elsewhere:</strong> these will point at a card in the trash until you change them.
            </p>
            <ul className="small" aria-label="Other things naming these cards">
              {uses.map((u, i) => (
                <li key={i}>
                  {u.cardName}: used by {u.usedBy}
                </li>
              ))}
            </ul>
          </>
        )}
        {error && <p className="error">{error}</p>}
      </div>
      <div className="modal-actions">
        <button onClick={onCancel}>Cancel</button>
        {decks.length > 0 && (
          <button disabled={busy || !impact} onClick={() => void go(false)}>
            Move to trash, keep decks
          </button>
        )}
        <button className="primary" disabled={busy || !impact} onClick={() => void go(decks.length > 0)}>
          {decks.length > 0 ? "Move to trash and remove from decks" : "Move to trash"}
        </button>
      </div>
    </Modal>
  );
}
