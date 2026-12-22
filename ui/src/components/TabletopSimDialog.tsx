// "Tabletop Simulator" for a deck: card sheets and a saved object, written
// into a folder.
import { useMemo, useState } from "react";
import { errorMessage } from "../api/client";
import { dialogs } from "../api/dialogs";
import type { Card, DeckEntry, SetupSnapshot } from "../api/types";
import { planSheets, ttsCards, writeTabletopSim, type SheetChoice } from "../render/tabletopSim";
import { Modal } from "./ui";

export function TabletopSimDialog({ deckName, entries, leaderId, cards, snap, onClose, onDone }: { deckName: string; entries: DeckEntry[]; leaderId: string | null | undefined; cards: Map<string, Card>; snap: SetupSnapshot; onClose: () => void; onDone: (message: string) => void }) {
  const [choice, setChoice] = useState<SheetChoice>("sharp");
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const { list, skipped } = useMemo(() => {
    // The leader comes first; a deck that also holds copies of it keeps them.
    const all = [...entries];
    if (leaderId) {
      const i = all.findIndex((e) => e.cardId === leaderId);
      const extra = i >= 0 ? all.splice(i, 1)[0].count : 0;
      all.unshift({ cardId: leaderId, count: extra + 1 });
    }
    return ttsCards(all, cards, snap);
  }, [entries, leaderId, cards, snap]);
  const sheets = useMemo(() => planSheets(list, choice), [list, choice]);
  const count = list.reduce((n, c) => n + c.count, 0);
  const width = sheets.length ? Math.min(...sheets.map((s) => s.cellW)) : 0;

  async function save() {
    setError(null);
    const folder = await dialogs.pickFolder("Save the Tabletop Simulator deck in");
    if (!folder) return;
    try {
      setBusy("Drawing…");
      const r = await writeTabletopSim(deckName, sheets, leaderId ?? null, snap, folder, (done, total) => setBusy(`Drawing image ${Math.min(done + 1, total)} of ${total}…`));
      onDone(`Saved ${r.object} and ${r.images.length} image${r.images.length === 1 ? "" : "s"}. In Tabletop Simulator, open Objects, Saved Objects and pick "${deckName}".`);
    } catch (e) {
      setError(errorMessage(e));
      setBusy(null);
    }
  }

  return (
    <Modal title="Tabletop Simulator" onClose={() => !busy && onClose()}>
      <div className="modal-body stack">
        <p>Saves this deck as card sheets and a saved object, so it appears in Tabletop Simulator with every copy, name and rules text in place.</p>
        <ol className="small">
          <li>
            Pick your Saved Objects folder: <code>Documents\My Games\Tabletop Simulator\Saves\Saved Objects</code>. Any other folder works too; copy the .json file there afterwards.
          </li>
          <li>In the game, open Objects, then Saved Objects, and pick the deck.</li>
          <li>To play online, open Upload, Cloud Manager at the top of the screen, click the up arrow (Upload All), then save the deck again. Until then only you see the pictures.</li>
        </ol>
        <label>
          Pictures
          <select value={choice} disabled={!!busy} onChange={(e) => setChoice(e.target.value as SheetChoice)}>
            <option value="sharp">Sharper cards (up to 29 on a sheet)</option>
            <option value="few">Fewer sheets (up to 69 on a sheet)</option>
          </select>
        </label>
        <p aria-label="Sheet summary">
          {count} card{count === 1 ? "" : "s"}, {list.length} different, on {sheets.length} sheet{sheets.length === 1 ? "" : "s"}
          {width > 0 && `, each card ${width} pixels wide`}.
        </p>
        {skipped.length > 0 && <p className="small danger-text">Left out (no card or no template): {[...new Set(skipped)].join(", ")}.</p>}
        {error && <p className="danger-text">{error}</p>}
        {busy && <p className="muted">{busy}</p>}
      </div>
      <div className="modal-actions">
        <button type="button" onClick={onClose} disabled={!!busy}>
          Cancel
        </button>
        <button type="button" className="primary" onClick={() => void save()} disabled={!!busy || list.length === 0}>
          Save deck…
        </button>
      </div>
    </Modal>
  );
}
