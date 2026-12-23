// Tester reports: what players of a tester version wrote, each with a
// replay to watch on the test bench.
import { useCallback, useEffect, useState } from "react";
import { Link, Navigate, useNavigate } from "react-router-dom";
import { api, call, errorMessage } from "../api/client";
import { dialogs } from "../api/dialogs";
import type { BenchView, Viewer } from "../api/types";
import { ConfirmDialog, Notice, PageHeader, formatDate } from "../components/ui";
import type { BenchArrival } from "../table/matchTools";
import { useApp } from "../state/AppContext";

interface TesterReport {
  file: string;
  gameVersion: string;
  writtenAt: string;
  tester: string;
  note: string;
  /** The turn it was written on; null for a report without a match. */
  turn: number | null;
  done: boolean;
}

const DEV: Viewer = { type: "developer" };
const reportApi = {
  list: () => call<TesterReport[]>("tester_reports"),
  add: (path: string) => call<string>("add_tester_report", { path }),
  setDone: (file: string, done: boolean) => call<void>("set_tester_report_done", { file, done }),
  remove: (file: string) => call<void>("delete_tester_report", { file }),
  open: (file: string) => call<BenchView>("open_tester_report", { file, viewer: DEV }),
};

export function TesterReports() {
  const { project } = useApp();
  const navigate = useNavigate();
  const [reports, setReports] = useState<TesterReport[] | null>(null);
  const [errors, setErrors] = useState<string[]>([]);
  const [message, setMessage] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [deleting, setDeleting] = useState<TesterReport | null>(null);
  const [replacing, setReplacing] = useState<TesterReport | null>(null);
  const id = project?.summary.id;

  const load = useCallback(async () => {
    try {
      setReports(await reportApi.list());
    } catch (e) {
      setErrors([errorMessage(e)]);
    }
  }, []);
  useEffect(() => {
    if (id) void load();
  }, [id, load]);

  if (!project) return <Navigate to="/projects" replace />;
  const readOnly = project.readOnly;

  const attempt = async (f: () => Promise<void>) => {
    setErrors([]);
    setMessage(null);
    setBusy(true);
    try {
      await f();
    } catch (e) {
      setErrors([errorMessage(e)]);
    } finally {
      setBusy(false);
    }
  };
  const add = () =>
    attempt(async () => {
      const files = await dialogs.pickReports();
      const failed: string[] = [];
      for (const f of files) {
        try {
          await reportApi.add(f);
        } catch (e) {
          failed.push(`${f.split(/[\\/]/).pop()}: ${errorMessage(e)}`);
        }
      }
      const added = files.length - failed.length;
      if (added > 0) setMessage(`Added ${added} ${added === 1 ? "report" : "reports"}.`);
      setErrors(failed);
      await load();
    });
  const watch = (r: TesterReport) =>
    attempt(async () => {
      setReplacing(null);
      const v = await reportApi.open(r.file);
      navigate("/bench", { state: { message: v.error } satisfies BenchArrival });
    });
  const askWatch = (r: TesterReport) =>
    attempt(async () => {
      if (await api.testMatchView(DEV)) setReplacing(r);
      else await watch(r);
    });

  const list = [...(reports ?? [])].sort((a, b) => Number(a.done) - Number(b.done));
  return (
    <>
      <PageHeader
        title="Tester reports"
        subtitle="What testers of your published game wrote, with a replay of what happened."
        actions={
          <button className="primary" disabled={readOnly || busy} onClick={() => void add()}>
            Add reports…
          </button>
        }
      />
      {errors.length > 0 && (
        <Notice kind="error" onDismiss={() => setErrors([])}>
          {errors.map((e, i) => (
            <div key={i}>{e}</div>
          ))}
        </Notice>
      )}
      {message && <Notice kind="success">{message}</Notice>}
      <ul className="opponent-list" aria-label="Tester reports">
        {list.map((r) => (
          <li key={r.file} className={`panel opponent-row${r.done ? " report-done" : ""}`} aria-label={`Report by ${r.tester || "someone"}`}>
            <div className="grow stack tight">
              <p className="report-note">{r.note}</p>
              <small className="muted">
                {r.tester || "No name"} · {formatDate(r.writtenAt)} · version {r.gameVersion}
                {r.turn !== null ? ` · turn ${r.turn} of a match` : " · without a match"}
              </small>
            </div>
            <div className="row wrap">
              {r.turn !== null && (
                <button className={r.done ? undefined : "primary"} disabled={busy} title="Open the match on the test bench, as the tester left it" onClick={() => void askWatch(r)}>
                  Watch
                </button>
              )}
              <label className="check">
                <input
                  type="checkbox"
                  checked={r.done}
                  disabled={readOnly || busy}
                  onChange={(e) => {
                    const done = e.target.checked;
                    void attempt(async () => {
                      await reportApi.setDone(r.file, done);
                      await load();
                    });
                  }}
                />
                Done
              </label>
              <button className="danger-text" disabled={readOnly || busy} onClick={() => setDeleting(r)}>
                Delete
              </button>
            </div>
          </li>
        ))}
      </ul>
      {reports?.length === 0 && (
        <p className="muted">
          No reports yet. On the <Link to="/publish">Publish</Link> screen, tick “This is a version for testers”. Players then get a Report button that makes a file to send
          to you; add those files here.
        </p>
      )}
      {deleting && (
        <ConfirmDialog
          title="Delete this report?"
          message={<p>The note and its replay are removed from this project.</p>}
          confirmLabel="Delete"
          danger
          onConfirm={() => {
            const { file } = deleting;
            setDeleting(null);
            void attempt(async () => {
              await reportApi.remove(file);
              await load();
            });
          }}
          onCancel={() => setDeleting(null)}
        />
      )}
      {replacing && (
        <ConfirmDialog
          title="Close the running test match?"
          message={<p>Watching this report takes the place of the match on the test bench, which is lost unless you save it as a replay first.</p>}
          confirmLabel="Watch the report"
          onConfirm={() => void watch(replacing)}
          onCancel={() => setReplacing(null)}
        />
      )}
    </>
  );
}
