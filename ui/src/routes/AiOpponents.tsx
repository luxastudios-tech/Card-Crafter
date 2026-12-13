// AI Opponents: the list of computer opponents for this game. The built-in
// levels (Easy, Normal) come first and can be copied; creator-made ones can
// be opened, duplicated, reordered (the order players see) and deleted.
import { useCallback, useEffect, useState } from "react";
import { Navigate, useNavigate } from "react-router-dom";
import { api, errorMessage } from "../api/client";
import type { SetupItem, SetupSnapshot } from "../api/types";
import { ConfirmDialog, Modal, Notice, PageHeader } from "../components/ui";
import { newOpponent, type BaseSkill, type OpponentData } from "../opponents/model";
import { AI_LEVELS } from "../table/computer";
import { useApp } from "../state/AppContext";

type Opponent = SetupItem<OpponentData>;

function uniqueName(base: string, taken: string[]): string {
  const lower = taken.map((t) => t.toLowerCase());
  let name = base.slice(0, 60);
  for (let n = 2; lower.includes(name.toLowerCase()); n++) name = `${base} ${n}`.slice(0, 60);
  return name;
}

function NewOpponentDialog({ start, onClose, onCreate }: { start: BaseSkill; onClose: () => void; onCreate: (name: string, base: BaseSkill) => Promise<void> }) {
  const [name, setName] = useState("");
  const [base, setBase] = useState<BaseSkill>(start);
  const [error, setError] = useState<string | null>(null);
  return (
    <Modal title="New computer opponent" onClose={onClose}>
      <label>
        Name
        <input aria-label="Name" value={name} maxLength={60} onChange={(e) => setName(e.target.value)} placeholder="e.g. Super Healer" />
      </label>
      <label>
        Start from
        <select aria-label="Start from" value={base} onChange={(e) => setBase(e.target.value as BaseSkill)}>
          {AI_LEVELS.map((l) => (
            <option key={l.id} value={l.id}>
              {l.name}: {l.help}
            </option>
          ))}
        </select>
      </label>
      {error && <Notice kind="error">{error}</Notice>}
      <div className="modal-actions">
        <button onClick={onClose}>Cancel</button>
        <button
          className="primary"
          disabled={!name.trim()}
          onClick={() => {
            setError(null);
            onCreate(name.trim(), base).catch((e) => setError(errorMessage(e)));
          }}
        >
          Create and open
        </button>
      </div>
    </Modal>
  );
}

export function AiOpponents() {
  const { project } = useApp();
  const navigate = useNavigate();
  const [snap, setSnap] = useState<SetupSnapshot | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [creating, setCreating] = useState<BaseSkill | null>(null);
  const [deleting, setDeleting] = useState<Opponent | null>(null);
  const [message, setMessage] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      setSnap(await api.getSetup());
    } catch (e) {
      setError(errorMessage(e));
    }
  }, []);
  useEffect(() => {
    if (project) void load();
  }, [project, load]);

  if (!project) return <Navigate to="/projects" replace />;
  if (!snap) return error ? <Notice kind="error">{error}</Notice> : <p className="muted">Loading…</p>;
  const readOnly = project.readOnly;
  const list = snap.aiOpponents as Opponent[];
  const names = list.map((o) => o.name);

  async function create(name: string, base: BaseSkill) {
    const out = await api.saveSetupItem("aiOpponent", { id: null, name, data: newOpponent(base) });
    navigate(`/opponents/${out.id}`);
  }

  async function duplicate(o: Opponent) {
    try {
      const out = await api.saveSetupItem("aiOpponent", { id: null, name: uniqueName(`${o.name} (copy)`, names), data: o.data });
      navigate(`/opponents/${out.id}`);
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  async function move(i: number, by: number) {
    const ids = list.map((o) => o.id);
    const j = i + by;
    if (j < 0 || j >= ids.length) return;
    [ids[i], ids[j]] = [ids[j], ids[i]];
    try {
      await api.reorderSetupItems("aiOpponent", ids);
      await load();
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  async function remove(o: Opponent) {
    setDeleting(null);
    try {
      await api.deleteSetupItem("aiOpponent", o.id, true);
      setMessage(`Deleted "${o.name}".`);
      await load();
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  return (
    <>
      <PageHeader
        title="AI Opponents"
        subtitle="Computer opponents for your game: what each one tries to do, how well it plays and how it behaves. Players pick them where they choose who plays a seat."
        actions={
          <button className="primary" disabled={readOnly} onClick={() => setCreating("normal")}>
            New opponent
          </button>
        }
      />
      {error && (
        <Notice kind="error" onDismiss={() => setError(null)}>
          {error}
        </Notice>
      )}
      {message && <Notice kind="success">{message}</Notice>}
      <ul className="opponent-list" aria-label="Computer opponents">
        {AI_LEVELS.map((l) => (
          <li key={l.id} className="panel opponent-row">
            <div className="grow stack tight">
              <strong>{l.name}</strong>
              <small className="muted">{l.help}</small>
              <small className="badge">Built in</small>
            </div>
            <div className="row">
              <button disabled={readOnly} onClick={() => setCreating(l.id)} title={`Make a new opponent that starts from ${l.name}`}>
                Copy
              </button>
            </div>
          </li>
        ))}
        {list.map((o, i) => (
          <li key={o.id} className="panel opponent-row">
            <div className="grow stack tight">
              <strong>{o.name}</strong>
              <small className="muted">
                Starts from {o.data.base === "easy" ? "Easy" : "Normal"}
                {o.data.description ? ` · ${o.data.description}` : ""}
              </small>
              <div className="row">
                {o.isDemo && <small className="badge">Demo</small>}
                {o.data.hidden && <small className="badge">Hidden from players</small>}
              </div>
            </div>
            <div className="row">
              <button onClick={() => navigate(`/opponents/${o.id}`)}>Edit</button>
              <button disabled={readOnly} onClick={() => void duplicate(o)}>
                Duplicate
              </button>
              <button disabled={readOnly || i === 0} aria-label={`Move ${o.name} up`} onClick={() => void move(i, -1)}>
                ↑
              </button>
              <button disabled={readOnly || i === list.length - 1} aria-label={`Move ${o.name} down`} onClick={() => void move(i, 1)}>
                ↓
              </button>
              <button className="danger-text" disabled={readOnly} onClick={() => setDeleting(o)}>
                Delete
              </button>
            </div>
          </li>
        ))}
      </ul>
      {list.length === 0 && (
        <p className="muted">
          No opponents of your own yet. Copy Easy or Normal to make one, such as a "Super Healer" that races to build up its Health, or a tutorial partner that never goes for the win.
        </p>
      )}
      {creating && <NewOpponentDialog start={creating} onClose={() => setCreating(null)} onCreate={create} />}
      {deleting && (
        <ConfirmDialog
          title={`Delete "${deleting.name}"?`}
          message={<p>Players can no longer pick it. Saved matches against it still replay.</p>}
          confirmLabel="Delete"
          danger
          onConfirm={() => void remove(deleting)}
          onCancel={() => setDeleting(null)}
        />
      )}
    </>
  );
}
