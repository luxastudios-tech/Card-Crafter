// Save many cards as pictures, one PNG each, into a folder.
import { useMemo, useRef, useState } from "react";
import { api, errorMessage } from "../api/client";
import { dialogs } from "../api/dialogs";
import type { Card, CardQuery, SetupSnapshot, TemplateData } from "../api/types";
import { Modal, Notice } from "../components/ui";
import { backSideCard } from "../render/back";
import { exportCardsToFolder } from "../render/exportPng";
import { templateForCard, type CardLike } from "../render/resolve";

export interface ImageScope {
  id: string;
  label: string;
  count: number;
  /** The cards, or the library query that finds them. */
  cards: Card[] | CardQuery;
}

const SIZES = [
  { scale: 1, label: "Full size (for printing)" },
  { scale: 0.5, label: "Half size (for sharing)" },
  { scale: 0.25, label: "Quarter size (small previews)" },
];

/** What to draw for a list of cards: fronts, and back sides when asked. Cards without a template are listed in `skipped`. */
export function imagesFor(cards: Card[], snap: SetupSnapshot, backs: boolean): { items: { template: TemplateData; card: CardLike }[]; skipped: string[] } {
  const items: { template: TemplateData; card: CardLike }[] = [];
  const skipped: string[] = [];
  for (const c of cards) {
    const t = templateForCard(c, snap);
    if (t) items.push({ template: t.data, card: c });
    else skipped.push(c.name);
    const back = backs ? backSideCard(c, snap) : null;
    const bt = back && templateForCard(back, snap);
    if (back && bt) items.push({ template: bt.data, card: back.name === c.name ? { ...back, name: `${c.name} (back)` } : back });
  }
  return { items, skipped };
}

export function SaveImagesDialog({ scopes, initial, snap, onClose, onDone }: { scopes: ImageScope[]; initial?: string; snap: SetupSnapshot; onClose: () => void; onDone: (message: string) => void }) {
  const usable = useMemo(() => scopes.filter((s) => s.count > 0), [scopes]);
  const [scopeId, setScopeId] = useState(usable.find((s) => s.id === initial)?.id ?? usable[0]?.id ?? "");
  const [scale, setScale] = useState(1);
  const [backs, setBacks] = useState(true);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const stop = useRef(false);
  const scope = usable.find((s) => s.id === scopeId);

  async function save() {
    if (!scope) return;
    setError(null);
    stop.current = false;
    try {
      const folder = await dialogs.pickFolder("Save card images in");
      if (!folder) return;
      setBusy("Loading cards…");
      const cards = Array.isArray(scope.cards) ? scope.cards : (await api.queryCards(scope.cards)).cards;
      const { items, skipped } = imagesFor(cards, snap, backs);
      const r = await exportCardsToFolder(items, snap, folder, {
        scale,
        onProgress: (done, total) => {
          setBusy(`Saving image ${Math.min(done + 1, total)} of ${total}…`);
          return !stop.current;
        },
      });
      const left = [...(skipped.length ? [`no template: ${skipped.join(", ")}`] : []), ...(r.failed.length ? [`could not be drawn: ${r.failed.join(", ")}`] : [])];
      onDone(`${stop.current ? "Stopped. Saved" : "Saved"} ${r.written.length} ${r.written.length === 1 ? "image" : "images"} in ${folder}.${left.length ? ` Left out, ${left.join("; ")}.` : ""}`);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(null);
    }
  }

  return (
    <Modal title="Save cards as images" onClose={() => !busy && onClose()}>
      <div className="stack">
        <p className="muted small">One PNG picture for each card, named after the card. Files already in the folder are never replaced.</p>
        <fieldset disabled={!!busy}>
          <legend>Cards</legend>
          {usable.map((s) => (
            <label key={s.id} className="check">
              <input type="radio" name="image-scope" checked={scopeId === s.id} onChange={() => setScopeId(s.id)} />
              {s.label} ({s.count})
            </label>
          ))}
        </fieldset>
        <label>
          Size
          <select value={scale} disabled={!!busy} onChange={(e) => setScale(Number(e.target.value))}>
            {SIZES.map((s) => (
              <option key={s.scale} value={s.scale}>
                {s.label}
              </option>
            ))}
          </select>
        </label>
        <label className="check">
          <input type="checkbox" checked={backs} disabled={!!busy} onChange={(e) => setBacks(e.target.checked)} />
          Back sides of double-sided cards too
        </label>
        {busy && <p className="muted" role="status">{busy}</p>}
        {error && <Notice kind="error">{error}</Notice>}
        <div className="modal-actions">
          {busy ? (
            <button type="button" onClick={() => (stop.current = true)}>
              Stop
            </button>
          ) : (
            <button type="button" onClick={onClose}>
              Cancel
            </button>
          )}
          <button type="button" className="primary" disabled={!!busy || !scope} onClick={() => void save()}>
            Save images…
          </button>
        </div>
      </div>
    </Modal>
  );
}
