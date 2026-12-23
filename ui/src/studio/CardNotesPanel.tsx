// A card's private notes and to-dos. They save by themselves, apart from the
// card, and never leave the project.
import { useCallback, useEffect, useRef, useState } from "react";
import { errorMessage } from "../api/client";
import { studioApi, type BoardColumn, type CardNotes } from "./api";

const EMPTY: CardNotes = { text: "", todos: [] };

export function CardNotesPanel({ cardId, disabled }: { cardId: string; disabled: boolean }) {
  const [notes, setNotes] = useState<CardNotes | null>(null);
  const [columns, setColumns] = useState<BoardColumn[]>([]);
  const [draft, setDraft] = useState("");
  /** Open from the start when there is something to read. */
  const [startOpen, setStartOpen] = useState(false);
  const [error, setError] = useState<string | null>(null);
  /** Notes typed but not saved yet, with the card they belong to. */
  const pending = useRef<{ id: string; notes: CardNotes } | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const queue = useRef<Promise<unknown>>(Promise.resolve());

  const flush = useCallback(() => {
    if (timer.current) clearTimeout(timer.current);
    timer.current = null;
    const p = pending.current;
    if (!p) return;
    pending.current = null;
    // One save after the other, so an older one never lands last.
    queue.current = queue.current
      .then(() => studioApi.saveCardNotes(p.id, p.notes))
      .then(
        () => setError(null),
        (e) => setError(`Your notes were not saved: ${errorMessage(e)}`),
      );
  }, []);

  useEffect(() => {
    studioApi.board().then((b) => setColumns(b ?? []), () => setColumns([]));
  }, []);

  useEffect(() => {
    let stale = false;
    setNotes(null);
    setDraft("");
    setError(null);
    queue.current
      .then(() => studioApi.cardNotes())
      .then(
        (all) => {
          if (stale) return;
          const n = all?.[cardId] ?? EMPTY;
          setStartOpen(!!n.text || n.todos.length > 0);
          setNotes(n);
        },
        () => !stale && setNotes(EMPTY),
      );
    return () => {
      stale = true;
      // Leaving the card saves what was typed last.
      flush();
    };
  }, [cardId, flush]);

  if (!notes) return null;
  const change = (next: CardNotes, now: boolean) => {
    setNotes(next);
    pending.current = { id: cardId, notes: next };
    if (timer.current) clearTimeout(timer.current);
    if (now) flush();
    else timer.current = setTimeout(flush, 800);
  };
  const setStatus = async (status: string) => {
    try {
      await studioApi.setCardStatus([cardId], status || null);
      setNotes((n) => n && { ...n, status: status || undefined });
    } catch (e) {
      setError(errorMessage(e));
    }
  };
  const add = () => {
    if (!draft.trim()) return;
    change({ ...notes, todos: [...notes.todos, { text: draft.trim(), done: false }] }, true);
    setDraft("");
  };
  const open = notes.todos.filter((t) => !t.done).length;
  return (
    <details className="card-notes" open={startOpen}>
      <summary>
        Private notes{columns.some((c) => c.id === notes.status) && <span className="badge">{columns.find((c) => c.id === notes.status)!.name}</span>}
        {open > 0 && <span className="badge warning">{open} to do</span>}
      </summary>
      <div className="stack">
        <p className="muted small">Only you see these. They are saved as you type and are never part of a published game, addon or card file.</p>
        {columns.length > 0 && (
          <label>
            Status
            <select value={notes.status ?? ""} disabled={disabled} onChange={(e) => void setStatus(e.target.value)}>
              <option value="">No status</option>
              {columns.map((c) => (
                <option key={c.id} value={c.id}>
                  {c.name}
                </option>
              ))}
            </select>
          </label>
        )}
        <label>
          Notes
          <textarea rows={3} maxLength={10000} value={notes.text} disabled={disabled} onChange={(e) => change({ ...notes, text: e.target.value }, false)} onBlur={flush} />
        </label>
        {notes.todos.length > 0 && (
          <ul className="plain-list todo-list" aria-label="To-dos">
            {notes.todos.map((t, i) => (
              <li key={i} className="row">
                <label className="check grow">
                  <input
                    type="checkbox"
                    checked={t.done}
                    disabled={disabled}
                    onChange={(e) => change({ ...notes, todos: notes.todos.map((x, j) => (j === i ? { ...x, done: e.target.checked } : x)) }, true)}
                  />
                  <span className={t.done ? "todo-done" : undefined}>{t.text}</span>
                </label>
                <button type="button" className="link small" disabled={disabled} aria-label={`Remove to-do: ${t.text}`} onClick={() => change({ ...notes, todos: notes.todos.filter((_, j) => j !== i) }, true)}>
                  Remove
                </button>
              </li>
            ))}
          </ul>
        )}
        <div className="row">
          <input
            className="grow"
            aria-label="New to-do"
            placeholder="Add a to-do"
            maxLength={300}
            value={draft}
            disabled={disabled}
            onChange={(e) => setDraft(e.target.value)}
            onKeyDown={(e) => {
              if (e.key !== "Enter") return;
              // Enter adds the to-do instead of saving the card.
              e.preventDefault();
              add();
            }}
          />
          <button type="button" disabled={disabled || !draft.trim()} onClick={add}>
            Add
          </button>
        </div>
        {error && <p className="error small">{error}</p>}
      </div>
    </details>
  );
}
