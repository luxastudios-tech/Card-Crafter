// "Deck picture": one image of the whole deck, to share or keep.
import { useEffect, useMemo, useState } from "react";
import { api, errorMessage } from "../api/client";
import { dialogs } from "../api/dialogs";
import type { Card, DeckEntry, SetupSnapshot } from "../api/types";
import { Modal, Notice } from "../components/ui";
import { safeName } from "../render/printSheet";
import { drawDeckPicture, pictureCards } from "./deckPicture";

export function DeckPictureDialog({ name, entries, leaderId, leaderLabel, cards, snap, onClose, onDone }: { name: string; entries: DeckEntry[]; leaderId: string | null; leaderLabel: string; cards: Map<string, Card>; snap: SetupSnapshot; onClose: () => void; onDone: (message: string) => void }) {
  const [dark, setDark] = useState(true);
  const [png, setPng] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const items = useMemo(() => pictureCards(entries, leaderId, cards, snap), [entries, leaderId, cards, snap]);
  useEffect(() => {
    let stale = false;
    setPng(null);
    setError(null);
    drawDeckPicture(name, items, entries, cards, snap, leaderLabel, { dark }).then(
      (p) => !stale && setPng(p),
      (e) => !stale && setError(errorMessage(e)),
    );
    return () => {
      stale = true;
    };
  }, [name, items, entries, cards, snap, leaderLabel, dark]);
  const save = async () => {
    try {
      const dest = await dialogs.savePng(`${safeName(name)}.png`);
      if (!dest || !png) return;
      await api.writePng(dest, png, true);
      onDone(`Saved the deck picture to ${dest}.`);
    } catch (e) {
      setError(errorMessage(e));
    }
  };
  return (
    <Modal title="Deck picture" onClose={onClose}>
      <div className="stack deck-picture">
        <div className="segmented" role="group" aria-label="Background">
          <button type="button" aria-pressed={dark} onClick={() => setDark(true)}>
            Dark
          </button>
          <button type="button" aria-pressed={!dark} onClick={() => setDark(false)}>
            Light
          </button>
        </div>
        {error ? <Notice kind="error">{error}</Notice> : png ? <img src={png} alt={`Every card of ${name || "the deck"} with its number of copies`} /> : <p className="muted">Drawing the picture…</p>}
        <div className="modal-actions">
          <button type="button" onClick={onClose}>
            Cancel
          </button>
          <button type="button" className="primary" disabled={!png} onClick={() => void save()}>
            Save picture…
          </button>
        </div>
      </div>
    </Modal>
  );
}
