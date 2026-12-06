// Cards in the trash: restore them, or delete them for good.
import { useCallback, useEffect, useState } from "react";
import { Link, Navigate } from "react-router-dom";
import { api, errorMessage } from "../api/client";
import type { Card, SetupSnapshot } from "../api/types";
import { ConfirmDialog, Notice, PageHeader, formatDate } from "../components/ui";
import { nameOf } from "../setup/format";
import { useApp } from "../state/AppContext";

export function CardTrash() {
  const { project } = useApp();
  const [cards, setCards] = useState<Card[]>([]);
  const [snap, setSnap] = useState<SetupSnapshot | null>(null);
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [confirm, setConfirm] = useState<"selected" | "all" | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      const [s, p] = await Promise.all([api.getSetup(), api.queryCards({ trashed: true, sort: { by: "updated", descending: true } })]);
      setSnap(s);
      setCards(p.cards);
    } catch (e) {
      setError(errorMessage(e));
    }
  }, []);
  useEffect(() => {
    if (project) void load();
  }, [project, load]);

  if (!project) return <Navigate to="/projects" replace />;
  const ids = [...selected];
  const readOnly = project.readOnly;

  async function restore() {
    try {
      const n = await api.restoreCards(ids);
      setNotice(`Restored ${n} cards.`);
      setSelected(new Set());
      await load();
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  async function deleteForever() {
    const which = confirm;
    setConfirm(null);
    try {
      const n = which === "all" ? await api.emptyCardTrash(true) : await api.deleteCardsForever(ids, true);
      setNotice(`Deleted ${n} cards permanently.`);
      setSelected(new Set());
      await load();
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  return (
    <>
      <PageHeader
        title="Trash"
        subtitle={<Link to="/cards">← Back to cards</Link>}
        actions={
          <button className="danger-text" disabled={readOnly || cards.length === 0} onClick={() => setConfirm("all")}>
            Empty trash
          </button>
        }
      />
      {error && <Notice kind="error">{error}</Notice>}
      {notice && <Notice kind="success">{notice}</Notice>}
      <section className="panel">
        {cards.length === 0 ? (
          <p className="muted">The trash is empty.</p>
        ) : (
          <>
            <div className="actions">
              <button onClick={() => void restore()} disabled={readOnly || selected.size === 0}>
                Restore selected
              </button>
              <button className="danger-text" onClick={() => setConfirm("selected")} disabled={readOnly || selected.size === 0}>
                Delete selected permanently
              </button>
            </div>
            <table className="table" aria-label="Trashed cards">
              <thead>
                <tr>
                  <th className="check-col">
                    <input
                      type="checkbox"
                      aria-label="Select all"
                      checked={cards.every((c) => selected.has(c.id))}
                      onChange={(e) => setSelected(e.target.checked ? new Set(cards.map((c) => c.id)) : new Set())}
                    />
                  </th>
                  <th>Name</th>
                  <th>Type</th>
                  <th>Moved to trash</th>
                </tr>
              </thead>
              <tbody>
                {cards.map((c) => (
                  <tr key={c.id}>
                    <td className="check-col">
                      <input
                        type="checkbox"
                        aria-label={`Select ${c.name}`}
                        checked={selected.has(c.id)}
                        onChange={() => {
                          const next = new Set(selected);
                          if (next.has(c.id)) next.delete(c.id);
                          else next.add(c.id);
                          setSelected(next);
                        }}
                      />
                    </td>
                    <td>{c.name}</td>
                    <td>{snap ? nameOf(snap.cardTypes, c.cardTypeId) : ""}</td>
                    <td>{c.deletedAt ? formatDate(c.deletedAt) : ""}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </>
        )}
      </section>
      {confirm && (
        <ConfirmDialog
          title={confirm === "all" ? "Empty the trash?" : `Delete ${selected.size} cards permanently?`}
          danger
          confirmLabel="Delete permanently"
          message={<p>This cannot be undone from CardForge. A record of each deleted card is kept in the project&apos;s audit log.</p>}
          onConfirm={() => void deleteForever()}
          onCancel={() => setConfirm(null)}
        />
      )}
    </>
  );
}
