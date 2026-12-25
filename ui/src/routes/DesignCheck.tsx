// The design checker's screen: every card looked over for text that is hard
// to read, cut off or too near the edge, and for empty boxes.
import { useCallback, useEffect, useRef, useState } from "react";
import { Link, Navigate } from "react-router-dom";
import { api, errorMessage } from "../api/client";
import type { SetupSnapshot } from "../api/types";
import { Notice, PageHeader } from "../components/ui";
import { useApp } from "../state/AppContext";
import { findingText, type Affected, type DesignFinding } from "../templates/designCheck";
import { runDesignCheck, type DesignReport, type Progress } from "../templates/designRun";

const SIZES = [4, 5, 6, 7, 8];
const SIZE_KEY = "cardforge.designCheck.points";
const fineKey = (project: string) => `cardforge.designCheck.fine.${project}`;
/** Cards named before the list is folded. */
const SHOWN = 8;

function stored<T>(key: string, ok: (v: unknown) => v is T, otherwise: T): T {
  try {
    const v: unknown = JSON.parse(localStorage.getItem(key) ?? "null");
    return ok(v) ? v : otherwise;
  } catch {
    return otherwise;
  }
}
function store(key: string, v: unknown) {
  try {
    localStorage.setItem(key, JSON.stringify(v));
  } catch {
    /* storage unavailable: it lasts for this visit */
  }
}
const isSize = (v: unknown): v is number => typeof v === "number" && SIZES.includes(v);
const isList = (v: unknown): v is string[] => Array.isArray(v) && v.every((x) => typeof x === "string");

const cardLabel = (c: Affected) => (c.side ? `${c.cardName} (${c.side})` : c.cardName);

function Finding({ f, fine, onFine }: { f: DesignFinding; fine: boolean; onFine: (on: boolean) => void }) {
  const [all, setAll] = useState(false);
  const { title, help } = findingText(f);
  const cards = all ? f.cards : f.cards.slice(0, SHOWN);
  const older = f.cards.filter((c) => c.older).length;
  return (
    <li className={fine ? "muted" : undefined}>
      <div className="row wrap">
        <strong>{title}</strong>
        <span className="spacer" />
        <Link to={`/templates/${f.templateId}?layer=${encodeURIComponent(f.componentId)}`} aria-label={`Show ${f.layer} in the template`}>
          Show in the template
        </Link>
        <button type="button" className="link" aria-label={`${fine ? "Warn again" : "This is fine"}: ${title}`} onClick={() => onFine(!fine)}>
          {fine ? "Warn again" : "This is fine"}
        </button>
      </div>
      <p className="muted small">{help}</p>
      <p className="small">
        {f.cards.length} card{f.cards.length === 1 ? "" : "s"}:{" "}
        {cards.map((c, i) => (
          <span key={`${c.cardId}${c.side ?? ""}`}>
            {i > 0 && ", "}
            <Link to={`/cards/${c.cardId}`}>{cardLabel(c)}</Link>
          </span>
        ))}
        {f.cards.length > SHOWN && (
          <>
            {!all && ", … "}{" "}
            <button type="button" className="link" onClick={() => setAll(!all)}>
              {all ? "Show fewer" : `Show all ${f.cards.length}`}
            </button>
          </>
        )}
      </p>
      {older > 0 && (
        <p className="muted small">
          {older === f.cards.length ? (older === 1 ? "This card uses" : "These cards use") : `${older} of them use${older === 1 ? "s" : ""}`} an earlier version of the template. Update {older === 1 ? "it" : "them"} to see if that solves it.
        </p>
      )}
    </li>
  );
}

export function DesignCheck() {
  const { project } = useApp();
  const id = project?.summary.id;
  const [size, setSize] = useState(() => stored(SIZE_KEY, isSize, 4));
  const [fine, setFine] = useState<string[]>([]);
  const [showFine, setShowFine] = useState(false);
  const [snap, setSnap] = useState<SetupSnapshot | null>(null);
  const [report, setReport] = useState<DesignReport | null>(null);
  const [progress, setProgress] = useState<Progress | null>(null);
  const [running, setRunning] = useState(false);
  const [error, setError] = useState<string | null>(null);
  /** Only the latest run may show its result. */
  const run = useRef(0);

  const check = useCallback(async (minPoints: number) => {
    const mine = ++run.current;
    const stale = () => mine !== run.current;
    setRunning(true);
    setProgress(null);
    setError(null);
    try {
      const [s, cards] = await Promise.all([api.getSetup(), api.listCards({})]);
      const r = await runDesignCheck(cards, s, minPoints, (p) => !stale() && setProgress(p), stale);
      if (stale() || !r) return;
      setSnap(s);
      setReport(r);
    } catch (e) {
      if (!stale()) setError(errorMessage(e));
    } finally {
      if (!stale()) setRunning(false);
    }
  }, []);
  useEffect(() => {
    if (!id) return;
    setFine(stored(fineKey(id), isList, []));
    void check(size);
    return () => {
      run.current++;
    };
    // The size starts its own check when it is changed.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [id, check]);

  if (!project || !id) return <Navigate to="/projects" replace />;

  const setIsFine = (key: string, on: boolean) => {
    const next = on ? [...fine, key] : fine.filter((k) => k !== key);
    setFine(next);
    store(fineKey(id), next);
  };
  const findings = report?.findings ?? [];
  const open = findings.filter((f) => !fine.includes(f.key));
  const quiet = findings.length - open.length;
  const visible = showFine ? findings : open;
  const templates = (snap?.templates ?? []).filter((t) => visible.some((f) => f.templateId === t.id));
  const status = !progress ? "Reading the cards…" : progress.step === "pictures" ? `Looking at the pictures${progress.total ? `: ${progress.done} of ${progress.total}` : "…"}` : `Checking: ${progress.done} of ${progress.total}`;
  return (
    <>
      <PageHeader
        title="Design checker"
        subtitle="Looks over every card, its versions and its back side for text that is hard to read and boxes that stay empty. These are hints: nothing here stops you from publishing."
        actions={
          <button className="primary" disabled={running} onClick={() => void check(size)}>
            Check again
          </button>
        }
      />
      <div className="row wrap design-check-bar">
        <label className="inline">
          Warn about text smaller than
          <select
            aria-label="Smallest text size"
            value={size}
            onChange={(e) => {
              const n = Number(e.target.value);
              setSize(n);
              store(SIZE_KEY, n);
              void check(n);
            }}
          >
            {SIZES.map((n) => (
              <option key={n} value={n}>
                {n} points
              </option>
            ))}
          </select>
        </label>
        {quiet > 0 && (
          <label className="check">
            <input type="checkbox" checked={showFine} onChange={(e) => setShowFine(e.target.checked)} />
            Show {quiet} called fine
          </label>
        )}
        <span className="spacer" />
        <span className="muted small" role="status">
          {running ? status : report ? `${report.sides} card side${report.sides === 1 ? "" : "s"} checked` : ""}
        </span>
      </div>
      {error && <Notice kind="error">{error}</Notice>}
      {report && !running && report.sides === 0 && <p className="muted">No card has a template yet, so there is nothing to look at.</p>}
      {report && report.sides > 0 && open.length === 0 && !running && <Notice kind="success">Nothing stands out. Every text fits and is easy to read{quiet > 0 ? ", apart from what you called fine" : ""}.</Notice>}
      {templates.map((t) => {
        const mine = visible.filter((f) => f.templateId === t.id);
        return (
          <section key={t.id} className="panel stack" aria-label={t.name}>
            <h2>
              <Link to={`/templates/${t.id}`}>{t.name}</Link>
            </h2>
            <ul className="design-findings">
              {mine.map((f) => (
                <Finding key={f.key} f={f} fine={fine.includes(f.key)} onFine={(on) => setIsFine(f.key, on)} />
              ))}
            </ul>
          </section>
        );
      })}
      {!!report?.without.length && (
        <p className="muted small">
          {report.without.length} card{report.without.length === 1 ? " has" : "s have"} no template and {report.without.length === 1 ? "was" : "were"} left out.
        </p>
      )}
      {!!report?.unread && <p className="muted small">The colors of {report.unread} picture{report.unread === 1 ? "" : "s"} could not be read, so text on {report.unread === 1 ? "it" : "them"} was not checked for contrast.</p>}
    </>
  );
}
