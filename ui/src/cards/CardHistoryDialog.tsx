// A card's history: what it was after each earlier save. Look at one beside
// the card as it is now, see what differs, give it a name, or put it back.
import { useCallback, useEffect, useMemo, useState } from "react";
import { errorMessage } from "../api/client";
import type { Asset, Card, SetupSnapshot } from "../api/types";
import { Modal, Notice, formatDate } from "../components/ui";
import { CardFace } from "../render/CardFace";
import { studioApi, type CardState } from "../studio/api";
import { cardDifferences } from "./cardDiff";

export function CardHistoryDialog({ card, snap, assets, dirty, readOnly, onClose, onRestored }: { card: Card; snap: SetupSnapshot; assets: Asset[]; dirty: boolean; readOnly: boolean; onClose: () => void; onRestored: (c: Card, message: string) => void }) {
  const [list, setList] = useState<CardState[] | null>(null);
  const [openId, setOpenId] = useState<number | null>(null);
  const [note, setNote] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const load = useCallback(async () => {
    try {
      const l = await studioApi.cardHistory(card.id);
      setList(l);
      setOpenId((o) => o ?? l[0]?.id ?? null);
    } catch (e) {
      setError(errorMessage(e));
    }
  }, [card.id]);
  useEffect(() => void load(), [load]);
  const shown = list?.find((s) => s.id === openId);
  useEffect(() => setNote(shown?.note ?? ""), [shown]);
  const image = useMemo(() => {
    const m = new Map(assets.map((a) => [a.id, a.originalFilename]));
    return (id: string) => m.get(id);
  }, [assets]);
  const differences = useMemo(() => (shown ? cardDifferences(shown.card, card, snap, image) : []), [shown, card, snap, image]);
  /** What the save after each state changed, for the list. */
  const steps = useMemo(() => (list ?? []).map((s, i) => cardDifferences(s.card, i === 0 ? card : list![i - 1].card, snap, image).map((d) => d.label)), [list, card, snap, image]);
  const act = async (f: () => Promise<void>) => {
    setBusy(true);
    setError(null);
    try {
      await f();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  const restore = () =>
    act(async () => {
      const c = await studioApi.restoreCardState(card.id, shown!.id);
      onRestored(c, `Put back the card from ${formatDate(shown!.savedAt)}. What it was before that is in its history too.`);
    });
  return (
    <Modal title="Card history" onClose={() => !busy && onClose()}>
      <div className="stack card-history">
        <p className="muted small">What this card was after each earlier save, however it was changed. The newest 100 are kept, and every one you name.</p>
        {error && <Notice kind="error">{error}</Notice>}
        {list?.length === 0 && <p className="muted">Nothing yet. The first entry appears the next time this card changes.</p>}
        {list && list.length > 0 && (
          <div className="versions-split">
            <ul className="plain-list version-list" aria-label="Earlier saves">
              {list.map((s, i) => (
                <li key={s.id}>
                  <button type="button" className={s.id === openId ? "active" : ""} aria-current={s.id === openId || undefined} onClick={() => setOpenId(s.id)}>
                    <strong>{s.note || formatDate(s.savedAt)}</strong>
                    <small className="muted">
                      {s.note ? `${formatDate(s.savedAt)}. ` : ""}
                      {steps[i].length ? `Then changed: ${steps[i].slice(0, 3).join(", ")}${steps[i].length > 3 ? ` and ${steps[i].length - 3} more` : ""}` : "Then saved again"}
                    </small>
                  </button>
                </li>
              ))}
            </ul>
            {shown && (
              <div className="stack">
                <div className="history-faces">
                  <figure>
                    <CardFace card={shown.card} snap={snap} width={170} fallback={<p className="muted small">No template</p>} />
                    <figcaption className="muted small">Then</figcaption>
                  </figure>
                  <figure>
                    <CardFace card={card} snap={snap} width={170} fallback={<p className="muted small">No template</p>} />
                    <figcaption className="muted small">Now</figcaption>
                  </figure>
                </div>
                {differences.length === 0 ? (
                  <p className="muted small">No difference to the card now.</p>
                ) : (
                  <table className="table small" aria-label="Differences">
                    <thead>
                      <tr>
                        <th>What</th>
                        <th>Then</th>
                        <th>Now</th>
                      </tr>
                    </thead>
                    <tbody>
                      {differences.map((d) => (
                        <tr key={d.label}>
                          <td>{d.label}</td>
                          <td>{d.from || <span className="muted">none</span>}</td>
                          <td>{d.to || <span className="muted">none</span>}</td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                )}
                <form
                  className="row"
                  onSubmit={(e) => {
                    e.preventDefault();
                    if (!readOnly) void act(async () => (await studioApi.noteCardState(card.id, shown.id, note), await load()));
                  }}
                >
                  <label className="grow">
                    Name this one
                    <input value={note} maxLength={200} disabled={readOnly} placeholder="Before the buff" onChange={(e) => setNote(e.target.value)} />
                  </label>
                  <button type="submit" disabled={readOnly || busy || note.trim() === shown.note}>
                    Save name
                  </button>
                </form>
                {dirty && <p className="muted small">Compared with the card as last saved. Save or undo your changes before putting one back.</p>}
              </div>
            )}
          </div>
        )}
        <div className="modal-actions">
          <button type="button" onClick={onClose} disabled={busy}>
            Close
          </button>
          <button type="button" className="primary" disabled={!shown || differences.length === 0 || dirty || readOnly || busy} onClick={() => void restore()}>
            Put this one back
          </button>
        </div>
      </div>
    </Modal>
  );
}
