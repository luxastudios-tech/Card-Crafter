// Scenarios: the list of boards set up by hand (or saved from a test match)
// that matches can start from.
import { useCallback, useEffect, useState } from "react";
import { Link, Navigate, useNavigate } from "react-router-dom";
import { api, errorMessage } from "../api/client";
import type { Card, SetupSnapshot } from "../api/types";
import { ConfirmDialog, Modal, Notice, PageHeader } from "../components/ui";
import { missingCards, newScenario, uniqueName, whenText, type Scenario } from "../scenarios/model";
import { STATE_TEXT, hasPuzzles, puzzleApi, type PuzzleStatus } from "../puzzles/model";
import { useApp } from "../state/AppContext";

function NewScenarioDialog({ onClose, onCreate }: { onClose: () => void; onCreate: (name: string) => Promise<void> }) {
  const [name, setName] = useState("");
  const [error, setError] = useState<string | null>(null);
  return (
    <Modal title="New scenario" onClose={onClose}>
      <form
        className="stack"
        onSubmit={(e) => {
          e.preventDefault();
          setError(null);
          onCreate(name.trim()).catch((x) => setError(errorMessage(x)));
        }}
      >
        <label>
          Name
          <input aria-label="Name" value={name} maxLength={60} placeholder="e.g. One Health left" onChange={(e) => setName(e.target.value)} />
        </label>
        {error && <Notice kind="error">{error}</Notice>}
        <div className="modal-actions">
          <button type="button" onClick={onClose}>
            Cancel
          </button>
          <button type="submit" className="primary" disabled={!name.trim()}>
            Create and open
          </button>
        </div>
      </form>
    </Modal>
  );
}

function PuzzleBadge({ status }: { status: PuzzleStatus | undefined }) {
  return (
    <>
      <span className="badge">Puzzle</span>
      {status && <span className={`badge ${status.state === "solvable" ? "good" : "warning"}`}>{STATE_TEXT[status.state]}</span>}
    </>
  );
}

export function Scenarios() {
  const { project } = useApp();
  const navigate = useNavigate();
  const [snap, setSnap] = useState<SetupSnapshot | null>(null);
  const [cards, setCards] = useState<Map<string, Card>>(new Map());
  const [puzzles, setPuzzles] = useState<PuzzleStatus[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [creating, setCreating] = useState(false);
  const [deleting, setDeleting] = useState<Scenario | null>(null);

  const load = useCallback(async () => {
    try {
      const [s, c] = await Promise.all([api.getSetup(), api.listCards({})]);
      setCards(new Map(c.map((x) => [x.id, x])));
      setSnap(s);
      setPuzzles(hasPuzzles(s) ? await puzzleApi.statuses() : []);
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
  const list = snap.scenarios as Scenario[];
  const names = list.map((s) => s.name);

  const attempt = async (f: () => Promise<void>) => {
    setError(null);
    setMessage(null);
    try {
      await f();
    } catch (e) {
      setError(errorMessage(e));
    }
  };
  const create = async (name: string) => {
    const out = await api.saveSetupItem("scenario", { id: null, name, data: newScenario(snap) });
    navigate(`/scenarios/${out.id}`);
  };
  const duplicate = (s: Scenario) =>
    attempt(async () => {
      const out = await api.saveSetupItem("scenario", { id: null, name: uniqueName(`${s.name} (copy)`, names), data: s.data });
      navigate(`/scenarios/${out.id}`);
    });
  const move = (i: number, by: number) =>
    attempt(async () => {
      const ids = list.map((s) => s.id);
      [ids[i], ids[i + by]] = [ids[i + by], ids[i]];
      await api.reorderSetupItems("scenario", ids);
      await load();
    });
  const remove = (s: Scenario) =>
    attempt(async () => {
      setDeleting(null);
      await api.deleteSetupItem("scenario", s.id, true);
      setMessage(`Deleted "${s.name}".`);
      await load();
    });

  return (
    <>
      <PageHeader
        title="Scenarios"
        subtitle="Boards you set up by hand, to start test matches from. Try a card on the exact board you care about without playing up to it first, or make it a puzzle or a tutorial for your players."
        actions={
          <button className="primary" disabled={readOnly || !snap.rulesConfigured} onClick={() => setCreating(true)}>
            New scenario
          </button>
        }
      />
      {!snap.rulesConfigured && (
        <Notice kind="warning">
          A board needs the game's zones. Set them up in <Link to="/setup">Game setup</Link> first.
        </Notice>
      )}
      {error && (
        <Notice kind="error" onDismiss={() => setError(null)}>
          {error}
        </Notice>
      )}
      {message && <Notice kind="success">{message}</Notice>}
      <ul className="opponent-list" aria-label="Scenarios">
        {list.map((s, i) => {
          const placed = (s.data.cards ?? []).reduce((n, c) => n + (c.copies ?? 1), 0);
          const gone = missingCards(s.data, cards);
          return (
            <li key={s.id} className="panel opponent-row" aria-label={s.name}>
              <div className="grow stack tight">
                <span className="row wrap">
                  <strong>{s.name}</strong>
                  {s.data.tutorial && <span className="badge">Tutorial</span>}
                  {s.data.puzzle && <PuzzleBadge status={puzzles.find((p) => p.id === s.id)} />}
                </span>
                <small className="muted">
                  {whenText(s.data, snap)} · {placed} {placed === 1 ? "card" : "cards"} placed
                  {s.data.description ? ` · ${s.data.description}` : ""}
                </small>
                {gone > 0 && (
                  <small className="danger-text">
                    {gone} placed {gone === 1 ? "card is" : "cards are"} no longer in the game. Open it to remove {gone === 1 ? "it" : "them"}.
                  </small>
                )}
              </div>
              <div className="row">
                <button className="primary" disabled={gone > 0} onClick={() => navigate(`/bench?scenario=${s.id}`)}>
                  Test it
                </button>
                <button onClick={() => navigate(`/scenarios/${s.id}`)}>Edit</button>
                <button disabled={readOnly} onClick={() => void duplicate(s)}>
                  Duplicate
                </button>
                <button disabled={readOnly || i === 0} aria-label={`Move ${s.name} up`} onClick={() => void move(i, -1)}>
                  ↑
                </button>
                <button disabled={readOnly || i === list.length - 1} aria-label={`Move ${s.name} down`} onClick={() => void move(i, 1)}>
                  ↓
                </button>
                <button className="danger-text" disabled={readOnly} onClick={() => setDeleting(s)}>
                  Delete
                </button>
              </div>
            </li>
          );
        })}
      </ul>
      {list.length === 0 && (
        <p className="muted">
          No scenarios yet. Make one here, or play on the <Link to="/bench">Test bench</Link> and press Save as scenario to keep the board you have.
        </p>
      )}
      {creating && <NewScenarioDialog onClose={() => setCreating(false)} onCreate={create} />}
      {deleting && (
        <ConfirmDialog
          title={`Delete "${deleting.name}"?`}
          message={<p>Replays of matches that started from it still work.</p>}
          confirmLabel="Delete"
          danger
          onConfirm={() => void remove(deleting)}
          onCancel={() => setDeleting(null)}
        />
      )}
    </>
  );
}
