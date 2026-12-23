// The "Saved searches" menu of the card library: pick a saved set of
// filters, save the current one under a name, or delete one.
import { useEffect, useRef, useState } from "react";
import { errorMessage } from "../api/client";
import { ConfirmDialog, Modal, Notice } from "../components/ui";
import { studioApi } from "./api";
import { SEARCHES_KEY, readSearches, sameFilters, withSearch, type CardFilters, type SavedSearch } from "./searches";

export function SavedSearches({ projectId, filters, canSave, readOnly, onPick }: { projectId: string; filters: CardFilters; canSave: boolean; readOnly: boolean; onPick: (f: CardFilters) => void }) {
  const [list, setList] = useState<SavedSearch[]>([]);
  const [open, setOpen] = useState(false);
  const [naming, setNaming] = useState<string | null>(null);
  const [deleting, setDeleting] = useState<SavedSearch | null>(null);
  const [error, setError] = useState<string | null>(null);
  const box = useRef<HTMLDivElement>(null);

  useEffect(() => {
    let stale = false;
    setList([]);
    studioApi.document(SEARCHES_KEY).then(
      (d) => !stale && setList(readSearches(d)),
      () => undefined,
    );
    return () => {
      stale = true;
    };
  }, [projectId]);

  useEffect(() => {
    if (!open) return;
    const away = (e: MouseEvent) => !box.current?.contains(e.target as Node) && setOpen(false);
    const key = (e: KeyboardEvent) => e.key === "Escape" && setOpen(false);
    window.addEventListener("mousedown", away);
    window.addEventListener("keydown", key);
    return () => {
      window.removeEventListener("mousedown", away);
      window.removeEventListener("keydown", key);
    };
  }, [open]);

  const store = async (next: SavedSearch[]): Promise<boolean> => {
    try {
      await studioApi.saveDocument(SEARCHES_KEY, next);
      setList(next);
      setError(null);
      return true;
    } catch (e) {
      setError(errorMessage(e));
      return false;
    }
  };
  const current = list.find((s) => sameFilters(s.filters, filters));
  const taken = naming !== null && list.some((s) => s.name.toLowerCase() === naming.trim().toLowerCase());
  return (
    <div className="menu-wrap saved-searches" ref={box}>
      <button type="button" aria-haspopup="menu" aria-expanded={open} onClick={() => setOpen(!open)}>
        {current ? current.name : "Saved searches"} ▾
      </button>
      {open && (
        <ul className="menu" role="menu" aria-label="Saved searches">
          {list.map((s) => (
            <li key={s.id} className="row" role="none">
              <button type="button" role="menuitem" aria-current={s === current || undefined} onClick={() => (setOpen(false), onPick(s.filters))}>
                {s.name}
              </button>
              {!readOnly && (
                <button type="button" className="menu-delete" role="menuitem" aria-label={`Delete saved search ${s.name}`} onClick={() => (setOpen(false), setDeleting(s))}>
                  ✕
                </button>
              )}
            </li>
          ))}
          {list.length === 0 && (
            <li className="muted small" role="none">
              No saved searches yet.
            </li>
          )}
          {!readOnly && (
            <li role="none">
              <button type="button" role="menuitem" disabled={!canSave} title={canSave ? undefined : "Set a filter or a sort order first"} onClick={() => (setOpen(false), setNaming(current?.name ?? ""))}>
                Save this search…
              </button>
            </li>
          )}
        </ul>
      )}
      {naming !== null && (
        <Modal title="Save this search" onClose={() => (setNaming(null), setError(null))}>
          <form
            className="stack"
            onSubmit={(e) => {
              e.preventDefault();
              if (naming.trim()) void store(withSearch(list, naming, filters, crypto.randomUUID())).then((ok) => ok && setNaming(null));
            }}
          >
            <label>
              Name
              <input value={naming} maxLength={60} placeholder="Fire units that need art" onChange={(e) => setNaming(e.target.value)} />
            </label>
            {taken && <p className="muted small">A saved search has this name already. Saving replaces it.</p>}
            {error && <Notice kind="error">{error}</Notice>}
            <div className="modal-actions">
              <button type="button" onClick={() => (setNaming(null), setError(null))}>
                Cancel
              </button>
              <button type="submit" className="primary" disabled={!naming.trim()}>
                {taken ? "Replace" : "Save"}
              </button>
            </div>
          </form>
        </Modal>
      )}
      {deleting && (
        <ConfirmDialog
          title={`Delete the saved search "${deleting.name}"?`}
          message={
            <>
              <p>Only the saved filters go. No card changes.</p>
              {error && <p className="error">{error}</p>}
            </>
          }
          confirmLabel="Delete"
          danger
          onCancel={() => (setDeleting(null), setError(null))}
          onConfirm={() => void store(list.filter((s) => s.id !== deleting.id)).then((ok) => ok && setDeleting(null))}
        />
      )}
    </div>
  );
}
