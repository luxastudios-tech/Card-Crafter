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
import { CopyFromProject, type CopiedOpponent } from "../opponents/CopyFromProject";
import { STARTERS } from "../opponents/starters";
import { uniqueName } from "../scenarios/model";
import { useApp } from "../state/AppContext";

type Opponent = SetupItem<OpponentData>;

/** Where a new opponent starts from: "easy", "normal", "style:<id>" or "own:<id>". */
type Start = string;

/** The document a new opponent starts with. */
function startData(start: Start, own: Opponent[]): OpponentData {
  const mine = own.find((o) => `own:${o.id}` === start);
  if (mine) return mine.data;
  const style = STARTERS.find((s) => `style:${s.id}` === start);
  return style ? { ...newOpponent("normal"), ...style.data, description: style.description } : newOpponent(start as BaseSkill);
}

function NewOpponentDialog({ first, own, onClose, onCreate }: { first: Start; own: Opponent[]; onClose: () => void; onCreate: (name: string, start: Start) => Promise<void> }) {
  const [start, setStart] = useState<Start>(first);
  const suggest = (s: Start) => {
    const mine = own.find((o) => `own:${o.id}` === s);
    const base = mine ? `${mine.name} (copy)` : STARTERS.find((x) => `style:${x.id}` === s)?.name;
    return base ? uniqueName(base, own.map((o) => o.name)) : "";
  };
  const [name, setName] = useState(() => suggest(first));
  // A name typed by hand stays when another start is picked.
  const [typed, setTyped] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const help = AI_LEVELS.find((l) => l.id === start)?.help ?? STARTERS.find((s) => `style:${s.id}` === start)?.description ?? "Everything it does now, to change from there.";
  return (
    <Modal title="New computer opponent" onClose={onClose}>
      <label>
        Start from
        <select
          aria-label="Start from"
          value={start}
          onChange={(e) => {
            setStart(e.target.value);
            if (!typed) setName(suggest(e.target.value));
          }}
        >
          <optgroup label="Built in">
            {AI_LEVELS.map((l) => (
              <option key={l.id} value={l.id}>
                {l.name}
              </option>
            ))}
          </optgroup>
          <optgroup label="Ready-made styles">
            {STARTERS.map((s) => (
              <option key={s.id} value={`style:${s.id}`}>
                {s.name}
              </option>
            ))}
          </optgroup>
          {own.length > 0 && (
            <optgroup label="Opponents of this game">
              {own.map((o) => (
                <option key={o.id} value={`own:${o.id}`}>
                  {o.name}
                </option>
              ))}
            </optgroup>
          )}
        </select>
      </label>
      <p className="muted small">{help}</p>
      <label>
        Name
        <input
          aria-label="Name"
          value={name}
          maxLength={60}
          onChange={(e) => {
            setName(e.target.value);
            setTyped(e.target.value !== "");
          }}
          placeholder="e.g. Super Healer"
        />
      </label>
      {error && <Notice kind="error">{error}</Notice>}
      <div className="modal-actions">
        <button onClick={onClose}>Cancel</button>
        <button
          className="primary"
          disabled={!name.trim()}
          onClick={() => {
            setError(null);
            onCreate(name.trim(), start).catch((e) => setError(errorMessage(e)));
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
  const [creating, setCreating] = useState<Start | null>(null);
  const [copying, setCopying] = useState(false);
  const [copied, setCopied] = useState<CopiedOpponent[]>([]);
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

  async function create(name: string, start: Start) {
    const out = await api.saveSetupItem("aiOpponent", { id: null, name, data: startData(start, list) });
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
          <div className="row wrap">
            <button disabled={readOnly} onClick={() => setCopying(true)}>
              Copy from another project
            </button>
            <button className="primary" disabled={readOnly} onClick={() => setCreating("normal")}>
              New opponent
            </button>
          </div>
        }
      />
      {error && (
        <Notice kind="error" onDismiss={() => setError(null)}>
          {error}
        </Notice>
      )}
      {message && <Notice kind="success">{message}</Notice>}
      {copied.length > 0 && (
        <Notice kind={copied.some((c) => c.leftOut.length > 0) ? "warning" : "success"} onDismiss={() => setCopied([])}>
          Copied {copied.map((c) => `"${c.name}"`).join(", ")}.
          {copied
            .filter((c) => c.leftOut.length > 0)
            .map((c) => (
              <div key={c.id}>
                Left out of {c.name}:
                <ul>
                  {c.leftOut.map((x) => (
                    <li key={x}>{x}</li>
                  ))}
                </ul>
              </div>
            ))}
        </Notice>
      )}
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
      {copying && (
        <CopyFromProject
          current={project.summary}
          onClose={() => setCopying(false)}
          onCopied={(c) => {
            setCopying(false);
            setMessage(null);
            setCopied(c);
            void load();
          }}
        />
      )}
      {creating && <NewOpponentDialog first={creating} own={list} onClose={() => setCreating(null)} onCreate={create} />}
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
