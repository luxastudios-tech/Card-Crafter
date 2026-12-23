// The status board of the card library: cards in columns such as Idea, Needs
// art, Testing and Done. Drag a card to another column, or use its menu.
import { useEffect, useRef, useState } from "react";
import { errorMessage } from "../api/client";
import type { Card, SetupSnapshot } from "../api/types";
import { Modal, Notice } from "../components/ui";
import { nameOf } from "../setup/format";
import { studioApi, type BoardColumn, type CardNotes } from "./api";

/** Cards drawn per column until "Show all". */
const FIRST = 60;
const COLUMN = "data-board-column";

/** The column under the pointer ("" for the cards without a status). */
const columnAt = (x: number, y: number) => document.elementFromPoint?.(x, y)?.closest(`[${COLUMN}]`)?.getAttribute(COLUMN) ?? null;

interface Props {
  cards: Card[];
  snap: SetupSnapshot;
  columns: BoardColumn[];
  notes: Record<string, CardNotes>;
  selected: Set<string>;
  readOnly: boolean;
  onToggle: (id: string) => void;
  onOpen: (id: string) => void;
  /** Move cards to a column; `null` takes them off the board. */
  onMove: (ids: string[], column: string | null) => void;
  onEditColumns: () => void;
}

export function CardBoard({ cards, snap, columns, notes, selected, readOnly, onToggle, onOpen, onMove, onEditColumns }: Props) {
  const [all, setAll] = useState<Set<string>>(new Set());
  const [drag, setDrag] = useState<{ ids: string[]; x: number; y: number; over: string | null } | null>(null);
  /** Stops the listeners of a drag that is still going when the board goes away. */
  const stop = useRef<(() => void) | null>(null);
  useEffect(() => () => stop.current?.(), []);
  /** A drag ends with a click on the card, which must not open it. */
  const dragged = useRef(false);

  const known = new Set(columns.map((c) => c.id));
  const statusOf = (c: Card) => {
    const s = notes[c.id]?.status;
    return s && known.has(s) ? s : "";
  };
  const groups = [{ id: "", name: "No status" }, ...columns].map((c) => ({ ...c, cards: cards.filter((x) => statusOf(x) === c.id) }));

  const start = (e: React.PointerEvent, card: Card) => {
    dragged.current = false;
    if (readOnly || e.button !== 0 || (e.target as HTMLElement).closest("select, input")) return;
    // Dragging one of the selected cards takes them all along.
    const ids = selected.has(card.id) ? cards.filter((c) => selected.has(c.id)).map((c) => c.id) : [card.id];
    const from = { x: e.clientX, y: e.clientY };
    const move = (ev: PointerEvent) => {
      if (!dragged.current && Math.hypot(ev.clientX - from.x, ev.clientY - from.y) < 6) return;
      dragged.current = true;
      setDrag({ ids, x: ev.clientX, y: ev.clientY, over: columnAt(ev.clientX, ev.clientY) });
    };
    const key = (ev: KeyboardEvent) => ev.key === "Escape" && stop.current?.();
    const end = (ev: PointerEvent) => {
      stop.current?.();
      if (!dragged.current || ev.type !== "pointerup") return;
      const to = columnAt(ev.clientX, ev.clientY);
      const moved = to === null ? [] : ids.filter((id) => (cards.find((c) => c.id === id) ? statusOf(cards.find((c) => c.id === id)!) : "") !== to);
      if (moved.length) onMove(moved, to || null);
    };
    stop.current = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", end);
      window.removeEventListener("pointercancel", end);
      window.removeEventListener("keydown", key);
      stop.current = null;
      setDrag(null);
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", end);
    window.addEventListener("pointercancel", end);
    window.addEventListener("keydown", key);
  };

  return (
    <div className="stack">
      <div className="row">
        <p className="muted small grow">Drag cards between the columns. Selected cards move together. Only you see where a card is.</p>
        <button type="button" onClick={onEditColumns} disabled={readOnly}>
          Edit columns…
        </button>
      </div>
      <div className={`card-board${drag ? " dragging" : ""}`}>
        {groups.map((g) => (
          <section key={g.id} aria-label={g.name} className={`board-column${drag?.over === g.id ? " over" : ""}`} {...{ [COLUMN]: g.id }}>
            <h3>
              {g.name} <span className="muted">{g.cards.length}</span>
            </h3>
            <ul className="plain-list">
              {(all.has(g.id) ? g.cards : g.cards.slice(0, FIRST)).map((c) => {
                const type = snap.cardTypes.find((t) => t.id === c.cardTypeId);
                const open = notes[c.id]?.todos?.filter((t) => !t.done).length ?? 0;
                return (
                  <li key={c.id} className={`board-card${selected.has(c.id) ? " selected" : ""}${drag?.ids.includes(c.id) ? " moving" : ""}`} style={{ borderLeftColor: type?.data.color ?? "var(--border)" }} onPointerDown={(e) => start(e, c)}>
                    <div className="row">
                      <input type="checkbox" aria-label={`Select ${c.name}`} checked={selected.has(c.id)} onChange={() => onToggle(c.id)} />
                      <button type="button" className="link board-name" draggable={false} onClick={() => !dragged.current && onOpen(c.id)}>
                        {c.name}
                      </button>
                    </div>
                    <div className="row small">
                      <span className="muted grow">{nameOf(snap.cardTypes, c.cardTypeId)}</span>
                      {open > 0 && <span className="badge warning">{open} to do</span>}
                      <select aria-label={`Status of ${c.name}`} value={g.id} disabled={readOnly} onChange={(e) => onMove([c.id], e.target.value || null)}>
                        {groups.map((x) => (
                          <option key={x.id} value={x.id}>
                            {x.name}
                          </option>
                        ))}
                      </select>
                    </div>
                  </li>
                );
              })}
            </ul>
            {g.cards.length > FIRST && !all.has(g.id) && (
              <button type="button" className="link small" onClick={() => setAll(new Set([...all, g.id]))}>
                Show all {g.cards.length}
              </button>
            )}
          </section>
        ))}
      </div>
      {drag && (
        <div className="board-ghost" style={{ left: drag.x + 12, top: drag.y + 12 }} aria-hidden>
          {drag.ids.length === 1 ? cards.find((c) => c.id === drag.ids[0])?.name : `${drag.ids.length} cards`}
        </div>
      )}
    </div>
  );
}

/** Rename, add, remove and reorder the board's columns. */
export function BoardColumnsDialog({ columns, counts, onClose, onSaved }: { columns: BoardColumn[]; counts: Record<string, number>; onClose: () => void; onSaved: (c: BoardColumn[]) => void }) {
  const [list, setList] = useState(columns);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const swap = (i: number, j: number) => {
    const next = [...list];
    [next[i], next[j]] = [next[j], next[i]];
    setList(next);
  };
  const losing = columns.filter((c) => counts[c.id] && !list.some((x) => x.id === c.id));
  const save = async () => {
    setBusy(true);
    try {
      onSaved(await studioApi.saveBoard(list));
    } catch (e) {
      setError(errorMessage(e));
      setBusy(false);
    }
  };
  return (
    <Modal title="Columns of the status board" onClose={() => !busy && onClose()}>
      <form
        className="stack"
        onSubmit={(e) => {
          e.preventDefault();
          void save();
        }}
      >
        <ul className="plain-list stack tight" aria-label="Columns">
          {list.map((c, i) => (
            <li key={c.id} className="row">
              <input className="grow" aria-label={`Column ${i + 1}`} value={c.name} maxLength={40} required onChange={(e) => setList(list.map((x, j) => (j === i ? { ...x, name: e.target.value } : x)))} />
              <button type="button" aria-label={`Move ${c.name || "column"} earlier`} disabled={i === 0} onClick={() => swap(i, i - 1)}>
                ↑
              </button>
              <button type="button" aria-label={`Move ${c.name || "column"} later`} disabled={i === list.length - 1} onClick={() => swap(i, i + 1)}>
                ↓
              </button>
              <button type="button" className="danger-text" aria-label={`Remove ${c.name || "column"}`} disabled={list.length === 1} onClick={() => setList(list.filter((x) => x.id !== c.id))}>
                Remove
              </button>
            </li>
          ))}
        </ul>
        <div>
          <button type="button" disabled={list.length >= 20} onClick={() => setList([...list, { id: crypto.randomUUID(), name: "" }])}>
            Add a column
          </button>
        </div>
        {losing.map((c) => (
          <Notice key={c.id} kind="warning">
            {counts[c.id] === 1 ? "1 card" : `${counts[c.id]} cards`} in "{c.name}" will have no status. The cards themselves do not change.
          </Notice>
        ))}
        {error && <Notice kind="error">{error}</Notice>}
        <div className="modal-actions">
          <button type="button" onClick={onClose} disabled={busy}>
            Cancel
          </button>
          <button type="submit" className="primary" disabled={busy}>
            Save
          </button>
        </div>
      </form>
    </Modal>
  );
}
