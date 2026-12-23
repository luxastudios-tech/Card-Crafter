// Card tests: every recorded test with its latest result.
import { useEffect, useState } from "react";
import { Link, Navigate, useNavigate } from "react-router-dom";
import { api, errorMessage } from "../api/client";
import { autoRun, cardTestApi, failing, runCardTests, setAutoRun, showCardTestsOf, useCardTests, type CardTestResult } from "../cardtests/model";
import { ConfirmDialog, Modal, Notice, PageHeader } from "../components/ui";
import type { BenchArrival } from "../table/matchTools";
import { useApp } from "../state/AppContext";

const STATUS: Record<CardTestResult["status"], { label: string; kind: string }> = {
  same: { label: "Same result", kind: "good" },
  different: { label: "Different result", kind: "bad" },
  stopped: { label: "A move is refused", kind: "bad" },
  cannotStart: { label: "Cannot start", kind: "bad" },
};

export function CardTests() {
  const { project } = useApp();
  const navigate = useNavigate();
  const { results, running, error: runError } = useCardTests();
  const [names, setNames] = useState<Map<string, string>>(new Map());
  const [error, setError] = useState<string | null>(null);
  const [auto, setAuto] = useState(autoRun);
  const [renaming, setRenaming] = useState<{ test: CardTestResult; name: string } | null>(null);
  const [deleting, setDeleting] = useState<CardTestResult | null>(null);
  const [replacing, setReplacing] = useState<CardTestResult | null>(null);
  const id = project?.summary.id;

  useEffect(() => {
    if (!id) return;
    showCardTestsOf(id);
    void runCardTests();
    api.listCards({}).then(
      (cards) => setNames(new Map(cards.map((c) => [c.id, c.name]))),
      (e) => setError(errorMessage(e)),
    );
  }, [id]);

  if (!project) return <Navigate to="/projects" replace />;
  const readOnly = project.readOnly;

  const attempt = async (f: () => Promise<void>) => {
    setError(null);
    try {
      await f();
    } catch (e) {
      setError(errorMessage(e));
    }
  };
  const change = (f: () => Promise<void>) =>
    attempt(async () => {
      await f();
      await runCardTests();
    });
  const watch = (t: CardTestResult) =>
    attempt(async () => {
      setReplacing(null);
      const v = await cardTestApi.open(t.file, { type: "developer" });
      navigate("/bench", { state: { step: 0, message: v.error } satisfies BenchArrival });
    });
  const askWatch = (t: CardTestResult) =>
    attempt(async () => {
      if (await api.testMatchView({ type: "developer" })) setReplacing(t);
      else await watch(t);
    });

  const list = [...(results ?? [])].sort((a, b) => Number(failing(b)) - Number(failing(a)));
  const bad = list.filter(failing).length;
  return (
    <>
      <PageHeader
        title="Card tests"
        subtitle="Record what a card should do once. Homebrew plays it again after every change to your game and tells you when the result is different."
        actions={
          <button className="primary" disabled={running} onClick={() => void runCardTests()}>
            {running ? "Running…" : "Run all now"}
          </button>
        }
      />
      <label className="check">
        <input
          type="checkbox"
          checked={auto}
          onChange={(e) => {
            setAuto(e.target.checked);
            setAutoRun(e.target.checked);
          }}
        />
        Run after every change
      </label>
      {(error ?? runError) && (
        <Notice kind="error" onDismiss={error ? () => setError(null) : undefined}>
          {error ?? runError}
        </Notice>
      )}
      {list.length > 0 && (
        <p role="status">{bad === 0 ? "Every test gives its recorded result." : `Tests with a different result: ${bad} of ${list.length}.`}</p>
      )}
      <ul className="opponent-list" aria-label="Card tests">
        {list.map((t) => {
          const s = STATUS[t.status];
          const cards = t.cards.map((id) => names.get(id)).filter(Boolean);
          return (
            <li key={t.file} className="panel opponent-row" aria-label={t.name}>
              <div className="grow stack tight">
                <span>
                  <strong>{t.name}</strong>
                  <span className={`badge ${s.kind}`}>{s.label}</span>
                </span>
                <small className="muted">
                  {t.commands} {t.commands === 1 ? "move" : "moves"}
                  {cards.length > 0 ? ` · ${cards.slice(0, 4).join(", ")}${cards.length > 4 ? ` and ${cards.length - 4} more` : ""}` : ""}
                </small>
                {t.messages.length > 0 && (
                  <ul className="card-test-changes">
                    {t.messages.map((m, i) => (
                      <li key={i}>{m}</li>
                    ))}
                  </ul>
                )}
              </div>
              <div className="row wrap">
                {t.status === "different" && (
                  <button className="primary" disabled={readOnly || running} title="The new result is right: expect it from now on" onClick={() => void change(() => cardTestApi.accept(t.file))}>
                    Accept new result
                  </button>
                )}
                <button disabled={t.status === "cannotStart"} title="Open it on the test bench, move by move" onClick={() => void askWatch(t)}>
                  Watch
                </button>
                <button disabled={readOnly || !t.savedAt} onClick={() => setRenaming({ test: t, name: t.name })}>
                  Rename
                </button>
                <button className="danger-text" disabled={readOnly} onClick={() => setDeleting(t)}>
                  Delete
                </button>
              </div>
            </li>
          );
        })}
      </ul>
      {results?.length === 0 && (
        <p className="muted">
          No card tests yet. Play the card on the <Link to="/bench">Test bench</Link>, or start from a <Link to="/scenarios">scenario</Link>, and press Save as card test once it did what it should.
        </p>
      )}
      {!results && !runError && <p className="muted">Running…</p>}
      {renaming && (
        <Modal title="Rename card test" onClose={() => setRenaming(null)}>
          <form
            className="stack"
            onSubmit={(e) => {
              e.preventDefault();
              const { test, name } = renaming;
              setRenaming(null);
              void change(() => cardTestApi.rename(test.file, name.trim()));
            }}
          >
            <label>
              Name
              <input maxLength={80} value={renaming.name} onChange={(e) => setRenaming({ ...renaming, name: e.target.value })} />
            </label>
            <div className="modal-actions">
              <button type="button" onClick={() => setRenaming(null)}>
                Cancel
              </button>
              <button type="submit" className="primary" disabled={!renaming.name.trim()}>
                Rename
              </button>
            </div>
          </form>
        </Modal>
      )}
      {deleting && (
        <ConfirmDialog
          title={`Delete "${deleting.name}"?`}
          message={<p>The test is removed from this project. Your cards stay as they are.</p>}
          confirmLabel="Delete"
          danger
          onConfirm={() => {
            const { file } = deleting;
            setDeleting(null);
            void change(() => cardTestApi.remove(file));
          }}
          onCancel={() => setDeleting(null)}
        />
      )}
      {replacing && (
        <ConfirmDialog
          title="Close the running test match?"
          message={<p>Watching this test takes the place of the match on the test bench, which is lost unless you save it as a replay first.</p>}
          confirmLabel="Watch the test"
          onConfirm={() => void watch(replacing)}
          onCancel={() => setReplacing(null)}
        />
      )}
    </>
  );
}
