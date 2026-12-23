// Earlier versions of a deck: each save is kept, with an optional note.
// Compare one with the deck as it is now, and put it back.
import { useCallback, useEffect, useMemo, useState } from "react";
import { errorMessage } from "../api/client";
import type { Card, Deck, DeckEntry } from "../api/types";
import { Modal, Notice, formatDate } from "../components/ui";
import { studioApi, type DeckVersion } from "../studio/api";

export interface DeckChange {
  cardId: string;
  from: number;
  to: number;
}

/** Cards whose number of copies differs, going from one list to another. */
export function compareDecks(from: DeckEntry[], to: DeckEntry[]): DeckChange[] {
  const a = new Map(from.map((e) => [e.cardId, e.count]));
  const b = new Map(to.map((e) => [e.cardId, e.count]));
  return [...new Set([...a.keys(), ...b.keys()])].map((cardId) => ({ cardId, from: a.get(cardId) ?? 0, to: b.get(cardId) ?? 0 })).filter((c) => c.from !== c.to);
}

const size = (l: DeckEntry[]) => l.reduce((n, e) => n + e.count, 0);

export function DeckVersionsDialog({ deck, cards, dirty, readOnly, onClose, onRestored }: { deck: { id: string; cards: DeckEntry[]; leaderId: string | null }; cards: Map<string, Card>; dirty: boolean; readOnly: boolean; onClose: () => void; onRestored: (d: Deck, message: string) => void }) {
  const [list, setList] = useState<DeckVersion[] | null>(null);
  const [openId, setOpenId] = useState<number | null>(null);
  const [note, setNote] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const load = useCallback(async () => {
    try {
      const l = await studioApi.deckVersions(deck.id);
      setList(l);
      setOpenId((o) => o ?? l[1]?.id ?? l[0]?.id ?? null);
    } catch (e) {
      setError(errorMessage(e));
    }
  }, [deck.id]);
  useEffect(() => void load(), [load]);
  const shown = list?.find((v) => v.id === openId);
  useEffect(() => setNote(shown?.note ?? ""), [shown]);
  const name = (id: string | null) => (id ? (cards.get(id)?.name ?? "A deleted card") : "none");
  const changes = useMemo(() => (shown ? compareDecks(shown.cards, deck.cards).sort((a, b) => name(a.cardId).localeCompare(name(b.cardId))) : []), [shown, deck.cards, cards]);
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
  const saveNote = () => act(async () => (await studioApi.noteDeckVersion(deck.id, shown!.id, note), await load()));
  const restore = () =>
    act(async () => {
      const d = await studioApi.restoreDeckVersion(deck.id, shown!.id);
      onRestored(d, `Put back the version from ${formatDate(shown!.createdAt)}. The deck as it was before is in the list too.`);
    });
  const differs = changes.length > 0 || (shown && shown.leaderId !== deck.leaderId);
  return (
    <Modal title="Deck versions" onClose={() => !busy && onClose()}>
      <div className="stack deck-versions">
        <p className="muted small">Every save is kept here. A version with a note always stays; of the others, the newest 100 do.</p>
        {error && <Notice kind="error">{error}</Notice>}
        {list?.length === 0 && <p className="muted">No versions yet. The first one is kept the next time you save this deck.</p>}
        {list && list.length > 0 && (
          <div className="versions-split">
            <ul className="plain-list version-list" aria-label="Versions">
              {list.map((v, i) => (
                <li key={v.id}>
                  <button type="button" className={v.id === openId ? "active" : ""} aria-current={v.id === openId || undefined} onClick={() => setOpenId(v.id)}>
                    <strong>{v.note || (i === 0 ? "Latest save" : formatDate(v.createdAt))}</strong>
                    <small className="muted">
                      {v.note || i === 0 ? `${formatDate(v.createdAt)}, ` : ""}
                      {size(v.cards)} cards
                    </small>
                  </button>
                </li>
              ))}
            </ul>
            {shown && (
              <div className="stack">
                <form
                  className="row"
                  onSubmit={(e) => {
                    e.preventDefault();
                    if (!readOnly) void saveNote();
                  }}
                >
                  <label className="grow">
                    Note
                    <input value={note} maxLength={200} disabled={readOnly} placeholder="Before I cut the dragons" onChange={(e) => setNote(e.target.value)} />
                  </label>
                  <button type="submit" disabled={readOnly || busy || note.trim() === shown.note}>
                    Save note
                  </button>
                </form>
                <h4>From this version to the deck {dirty ? "on screen" : "now"}</h4>
                {!differs && <p className="muted small">No difference.</p>}
                <ul className="plain-list" aria-label="Differences">
                  {shown.leaderId !== deck.leaderId && (
                    <li>
                      Leader: {name(shown.leaderId)} changed to {name(deck.leaderId)}
                    </li>
                  )}
                  {changes.map((c) => (
                    <li key={c.cardId}>
                      <span className={c.to > c.from ? "diff-more" : "diff-less"}>
                        {c.to > c.from ? "+" : "−"}
                        {Math.abs(c.to - c.from)}
                      </span>{" "}
                      {name(c.cardId)}{" "}
                      <span className="muted small">
                        ({c.from} then, {c.to} now)
                      </span>
                    </li>
                  ))}
                </ul>
                {dirty && differs && <p className="muted small">Save or undo your changes before putting a version back.</p>}
              </div>
            )}
          </div>
        )}
        <div className="modal-actions">
          <button type="button" onClick={onClose} disabled={busy}>
            Close
          </button>
          <button type="button" className="primary" disabled={!shown || !differs || dirty || readOnly || busy} onClick={() => void restore()}>
            Put this version back
          </button>
        </div>
      </div>
    </Modal>
  );
}
