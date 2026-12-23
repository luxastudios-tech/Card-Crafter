// "Card gallery": save a small website of the game's cards, with search.
import { useEffect, useMemo, useState } from "react";
import { api, errorMessage } from "../api/client";
import { dialogs } from "../api/dialogs";
import type { Card, SetupSnapshot } from "../api/types";
import { Modal, Notice } from "../components/ui";
import { galleryItems, writeGallery } from "./build";

export function GalleryDialog({ snap, projectName, onClose, onDone }: { snap: SetupSnapshot; projectName: string; onClose: () => void; onDone: (message: string) => void }) {
  const [cards, setCards] = useState<Card[] | null>(null);
  const [title, setTitle] = useState(projectName);
  const [intro, setIntro] = useState("");
  const [text, setText] = useState(true);
  const [off, setOff] = useState<string[]>([]);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    void api
      .listCards({})
      .then(setCards)
      .catch((e) => setError(errorMessage(e)));
  }, []);
  const types = snap.cardTypes.map((t) => ({ id: t.id, name: t.name, count: (cards ?? []).filter((c) => c.cardTypeId === t.id && !c.deletedAt).length })).filter((t) => t.count > 0);
  const { items, skipped } = useMemo(() => galleryItems((cards ?? []).filter((c) => !c.deletedAt && !off.includes(c.cardTypeId)), snap, text), [cards, snap, off, text]);

  async function save() {
    setError(null);
    const folder = await dialogs.pickFolder("Save the card gallery in");
    if (!folder) return;
    try {
      setBusy("Drawing…");
      const page = await writeGallery(items, snap, folder, { title: title.trim() || projectName, intro, text }, (n, total) => setBusy(`Drawing card ${n + 1} of ${total}…`));
      onDone(`Saved the card gallery. Open ${page} in a web browser, or put its folder on a website.`);
    } catch (e) {
      setError(errorMessage(e));
      setBusy(null);
    }
  }

  return (
    <Modal title="Card gallery" onClose={() => !busy && onClose()}>
      <div className="stack">
        <p className="muted small">
          A folder with a web page of your cards that anyone can search and filter. It opens in any browser without the internet, and you can put the folder on a website to share it. Nothing is uploaded from here.
        </p>
        <label>
          Title
          <input value={title} maxLength={100} disabled={!!busy} onChange={(e) => setTitle(e.target.value)} />
        </label>
        <label>
          Introduction (optional)
          <textarea rows={3} value={intro} maxLength={2000} disabled={!!busy} onChange={(e) => setIntro(e.target.value)} />
        </label>
        {types.length > 1 && (
          <fieldset disabled={!!busy}>
            <legend>Card types</legend>
            <div className="row wrap">
              {types.map((t) => (
                <label key={t.id} className="check">
                  <input type="checkbox" checked={!off.includes(t.id)} onChange={(e) => setOff(e.target.checked ? off.filter((x) => x !== t.id) : [...off, t.id])} />
                  {t.name} ({t.count})
                </label>
              ))}
            </div>
          </fieldset>
        )}
        <label className="check">
          <input type="checkbox" checked={text} disabled={!!busy} onChange={(e) => setText(e.target.checked)} />
          Include the cards&apos; values as text (searchable, and readable with a screen reader)
        </label>
        <p aria-label="Gallery summary">
          {cards ? `${items.length} card${items.length === 1 ? "" : "s"}.` : "Loading cards…"}
          {skipped.length > 0 && <span className="muted"> Left out, no template: {skipped.slice(0, 8).join(", ")}{skipped.length > 8 ? ` and ${skipped.length - 8} more` : ""}.</span>}
        </p>
        {busy && <p className="muted">{busy}</p>}
        {error && <Notice kind="error">{error}</Notice>}
      </div>
      <div className="modal-actions">
        <button disabled={!!busy} onClick={onClose}>
          Cancel
        </button>
        <button className="primary" disabled={!!busy || !items.length} onClick={() => void save()}>
          Save gallery…
        </button>
      </div>
    </Modal>
  );
}
