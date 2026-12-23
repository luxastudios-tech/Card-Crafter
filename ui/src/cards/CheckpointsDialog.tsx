// Named checkpoints: name a moment of the card library, see what changed
// since, and put back only the cards ticked.
import { useCallback, useEffect, useMemo, useState } from "react";
import { errorMessage } from "../api/client";
import type { Card, SetupSnapshot } from "../api/types";
import { ConfirmDialog, Modal, Notice, formatDate } from "../components/ui";
import { CardFace } from "../render/CardFace";
import { studioApi, type Checkpoint, type CheckpointComparison } from "../studio/api";
import { cardDifferences } from "./cardDiff";

/** A card of the list on the right: what it was, and what it is if it is still there. */
interface Row {
  before: Card;
  now: Card | null;
  text: string;
}

const cardsWord = (n: number) => `${n} ${n === 1 ? "card" : "cards"}`;

export function CheckpointsDialog({ snap, readOnly, onClose, onRestored }: { snap: SetupSnapshot; readOnly: boolean; onClose: () => void; onRestored: (message: string) => void }) {
  const [list, setList] = useState<Checkpoint[] | null>(null);
  const [openId, setOpenId] = useState<number | null>(null);
  const [newName, setNewName] = useState("");
  const [name, setName] = useState("");
  const [compared, setCompared] = useState<CheckpointComparison | null>(null);
  const [picked, setPicked] = useState<Set<string>>(new Set());
  const [looking, setLooking] = useState<string | null>(null);
  const [deleting, setDeleting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const load = useCallback(async (open?: number) => {
    const l = await studioApi.checkpoints();
    setList(l);
    setOpenId((o) => open ?? (l.some((c) => c.id === o) ? o : (l[0]?.id ?? null)));
  }, []);
  useEffect(() => {
    load().catch((e) => setError(errorMessage(e)));
  }, [load]);
  const open = list?.find((c) => c.id === openId);
  useEffect(() => setName(open?.name ?? ""), [open]);
  const compare = useCallback(async (id: number) => {
    const c = await studioApi.compareCheckpoint(id);
    setCompared(c);
    return c;
  }, []);
  useEffect(() => {
    setCompared(null);
    setPicked(new Set());
    setLooking(null);
    if (openId === null) return;
    let stale = false;
    studioApi.compareCheckpoint(openId).then(
      (c) => !stale && setCompared(c),
      (e) => !stale && setError(errorMessage(e)),
    );
    return () => {
      stale = true;
    };
  }, [openId]);

  const act = async (f: () => Promise<void>) => {
    setBusy(true);
    setError(null);
    setMessage(null);
    try {
      await f();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  const rows = useMemo<Row[]>(() => {
    if (!compared) return [];
    const changed = compared.changed.map(({ before, now }) => {
      const parts = cardDifferences(before, now, snap).map((d) => d.label);
      return { before, now, text: parts.length ? `${parts.slice(0, 4).join(", ")}${parts.length > 4 ? ` and ${parts.length - 4} more` : ""}` : "Changed inside" };
    });
    const gone = compared.gone.map(({ before, inTrash }) => ({ before, now: null, text: inTrash ? "In the trash" : "Deleted for good" }));
    return [...changed, ...gone];
  }, [compared, snap]);
  const shown = rows.find((r) => r.before.id === looking);
  const differences = shown?.now ? cardDifferences(shown.before, shown.now, snap) : [];
  const toggle = (id: string) => {
    const next = new Set(picked);
    if (!next.delete(id)) next.add(id);
    setPicked(next);
  };

  const add = () =>
    act(async () => {
      const c = await studioApi.createCheckpoint(newName);
      setNewName("");
      await load(c.id);
      setMessage(`Kept ${cardsWord(c.cards)} as “${c.name}”.`);
    });
  const restore = () =>
    act(async () => {
      const r = await studioApi.restoreCheckpointCards(open!.id, [...picked]);
      const done = `Put back ${cardsWord(r.restored.length)} from “${open!.name}”.`;
      if (r.restored.length) onRestored(done);
      setPicked(new Set(r.failed.map((f) => f.id)));
      setLooking(null);
      await compare(open!.id);
      if (r.restored.length) setMessage(done);
      if (r.failed.length) setError(`${cardsWord(r.failed.length)} could not go back and ${r.failed.length === 1 ? "stays" : "stay"} as ${r.failed.length === 1 ? "it is" : "they are"}. ${r.failed.map((f) => `${f.name}: ${f.problems.join("; ")}`).join(". ")}`);
    });

  if (deleting && open)
    return (
      <ConfirmDialog
        title="Delete this checkpoint?"
        message={
          <p>
            <strong>{open.name}</strong> is forgotten and cards can no longer be put back from it. The cards themselves stay as they are.
          </p>
        }
        confirmLabel="Delete checkpoint"
        danger
        onCancel={() => setDeleting(false)}
        onConfirm={() => {
          setDeleting(false);
          void act(async () => {
            await studioApi.deleteCheckpoint(open.id, true);
            await load();
          });
        }}
      />
    );
  return (
    <Modal title="Checkpoints" onClose={() => !busy && onClose()}>
      <div className="stack card-history">
        <p className="muted small">A checkpoint keeps every card as it is at one moment. Later you can see what changed since and put back just the cards you choose. It keeps cards only, not decks or the game setup.</p>
        {error && <Notice kind="error">{error}</Notice>}
        {message && <Notice kind="success">{message}</Notice>}
        {!readOnly && (
          <form
            className="row"
            onSubmit={(e) => {
              e.preventDefault();
              if (newName.trim() && !busy) void add();
            }}
          >
            <label className="grow">
              Name this moment
              <input value={newName} maxLength={120} placeholder="Before the Fire rework" onChange={(e) => setNewName(e.target.value)} />
            </label>
            <button type="submit" className="primary" disabled={busy || !newName.trim()}>
              Make checkpoint
            </button>
          </form>
        )}
        {list?.length === 0 && <p className="muted">No checkpoints yet.</p>}
        {list && list.length > 0 && (
          <div className="versions-split">
            <ul className="plain-list version-list" aria-label="Checkpoints">
              {list.map((c) => (
                <li key={c.id}>
                  <button type="button" className={c.id === openId ? "active" : ""} aria-current={c.id === openId || undefined} disabled={busy} onClick={() => setOpenId(c.id)}>
                    <strong>{c.name}</strong>
                    <small className="muted">
                      {formatDate(c.createdAt)}, {cardsWord(c.cards)}
                    </small>
                  </button>
                </li>
              ))}
            </ul>
            {open && (
              <div className="stack">
                {!readOnly && (
                  <form
                    className="row"
                    onSubmit={(e) => {
                      e.preventDefault();
                      if (name.trim() && name.trim() !== open.name) void act(async () => (await studioApi.renameCheckpoint(open.id, name), await load()));
                    }}
                  >
                    <label className="grow">
                      Checkpoint name
                      <input value={name} maxLength={120} onChange={(e) => setName(e.target.value)} />
                    </label>
                    <button type="submit" disabled={busy || !name.trim() || name.trim() === open.name}>
                      Rename
                    </button>
                    <button type="button" className="danger" disabled={busy} onClick={() => setDeleting(true)}>
                      Delete…
                    </button>
                  </form>
                )}
                {!compared ? (
                  !error && <p className="muted">Comparing…</p>
                ) : (
                  <>
                    <p role="status">
                      Since then: <strong>{compared.changed.length}</strong> changed, <strong>{compared.gone.length}</strong> removed, <strong>{compared.added.length}</strong> new, {compared.unchanged} the same.
                    </p>
                    {rows.length > 0 && (
                      <>
                        <label className="check">
                          <input type="checkbox" checked={picked.size === rows.length} disabled={readOnly || busy} onChange={(e) => setPicked(new Set(e.target.checked ? rows.map((r) => r.before.id) : []))} /> All {cardsWord(rows.length)}
                        </label>
                        <ul className="plain-list checkpoint-rows" aria-label="Cards that changed">
                          {rows.map((r) => (
                            <li key={r.before.id} className="row">
                              <input type="checkbox" aria-label={`Put back ${r.before.name}`} checked={picked.has(r.before.id)} disabled={readOnly || busy} onChange={() => toggle(r.before.id)} />
                              <span className="grow">
                                <button type="button" className="link" aria-expanded={looking === r.before.id} onClick={() => setLooking(looking === r.before.id ? null : r.before.id)}>
                                  {r.before.name}
                                </button>{" "}
                                <span className="muted small">{r.text}</span>
                              </span>
                            </li>
                          ))}
                        </ul>
                      </>
                    )}
                    {shown && (
                      <div className="stack" role="group" aria-label={`${shown.before.name}, then and now`}>
                        <div className="history-faces">
                          <figure>
                            <CardFace card={shown.before} snap={snap} width={150} fallback={<p className="muted small">No template</p>} />
                            <figcaption className="muted small">Then</figcaption>
                          </figure>
                          {shown.now && (
                            <figure>
                              <CardFace card={shown.now} snap={snap} width={150} fallback={<p className="muted small">No template</p>} />
                              <figcaption className="muted small">Now</figcaption>
                            </figure>
                          )}
                        </div>
                        {differences.length > 0 && (
                          <ul className="plain-list small">
                            {differences.map((d) => (
                              <li key={d.label}>
                                <strong>{d.label}</strong>: {d.from || "none"} <span className="muted">then,</span> {d.to || "none"} <span className="muted">now</span>
                              </li>
                            ))}
                          </ul>
                        )}
                      </div>
                    )}
                    {compared.added.length > 0 && (
                      <details>
                        <summary>{cardsWord(compared.added.length)} made since then</summary>
                        <p className="small">{compared.added.map((c) => c.name).join(", ")}</p>
                        <p className="muted small">New cards stay as they are, whatever you put back.</p>
                      </details>
                    )}
                  </>
                )}
              </div>
            )}
          </div>
        )}
        <div className="modal-actions">
          <button type="button" onClick={onClose} disabled={busy}>
            Close
          </button>
          <button type="button" className="primary" disabled={readOnly || busy || picked.size === 0} title="What each card is now joins its history, so nothing is lost" onClick={() => void restore()}>
            Put back {picked.size > 0 ? cardsWord(picked.size) : "cards"}
          </button>
        </div>
      </div>
    </Modal>
  );
}
