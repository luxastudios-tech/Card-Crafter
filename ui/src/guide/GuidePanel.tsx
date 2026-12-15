import { useEffect, useState } from "react";
import { useLocation, useNavigate } from "react-router-dom";
import { api } from "../api/client";
import { useApp } from "../state/AppContext";
import { GUIDE_STEPS, type GuideFacts } from "./steps";
import { useGuide } from "./useGuide";

/** How often the open guide re-checks the current step while it is not done yet. */
const RECHECK_MS = 3000;

const NO_FACTS: GuideFacts = { projectOpen: false, setup: null, cards: null, decks: null };

/** Loads what the steps need to tick themselves off. Failures leave a step unticked; they never show an error. */
function useGuideFacts(active: boolean, watching: boolean): GuideFacts {
  const { project } = useApp();
  const location = useLocation();
  const [facts, setFacts] = useState<GuideFacts>(NO_FACTS);
  const [tick, setTick] = useState(0);
  const projectId = project?.summary.id ?? null;

  useEffect(() => {
    if (!active) return;
    if (!projectId) {
      setFacts(NO_FACTS);
      return;
    }
    let live = true;
    void Promise.all([
      api.getSetup().catch(() => null),
      api.listCards({}).catch(() => null),
      api.listDecks().catch(() => null),
    ]).then(([setup, cards, decks]) => {
      if (live) setFacts({ projectOpen: true, setup, cards, decks });
    });
    return () => {
      live = false;
    };
  }, [active, projectId, location.pathname, location.search, tick]);

  useEffect(() => {
    if (!active || !watching || !projectId) return;
    const t = window.setInterval(() => setTick((n) => n + 1), RECHECK_MS);
    return () => window.clearInterval(t);
  }, [active, watching, projectId]);

  return projectId ? facts : NO_FACTS;
}

/**
 * The getting started guide: a small panel in the corner that walks through
 * building a tiny game. It never blocks the screen under it, can be folded
 * away, and can be skipped at any step.
 */
export function GuidePanel() {
  const guide = useGuide();
  const navigate = useNavigate();
  const location = useLocation();
  const [folded, setFolded] = useState(false);
  const active = guide.status === "active";
  const step = GUIDE_STEPS[guide.step];
  const facts = useGuideFacts(active, !folded);
  const checks = GUIDE_STEPS.map((s) => (s.check ? s.check(facts) : null));
  const check = checks[guide.step];

  if (!active || !step) return null;

  const last = guide.step === GUIDE_STEPS.length - 1;
  const doneCount = checks.filter((c) => c?.done).length;
  const here = location.pathname === step.path.split("?")[0];
  const needsProject = step.id !== "project" && !facts.projectOpen;

  if (folded) {
    return (
      <button className="guide-fold" onClick={() => setFolded(false)} aria-label="Show the getting started guide">
        Guide · step {guide.step + 1} of {GUIDE_STEPS.length}
        {check?.done && <span aria-hidden> ✓</span>}
      </button>
    );
  }

  return (
    <aside className="guide-panel" aria-label="Getting started guide">
      <header className="guide-head">
        <div>
          <small className="muted">
            Getting started · step {guide.step + 1} of {GUIDE_STEPS.length}
          </small>
          <h3>{step.title}</h3>
        </div>
        <div className="guide-head-actions">
          <button className="icon" onClick={() => setFolded(true)} title="Fold the guide into a small button" aria-label="Fold guide">
            –
          </button>
          <button className="icon" onClick={() => void guide.skip()} title="Close the guide. Reopen it any time from Home or Settings." aria-label="Close guide">
            ×
          </button>
        </div>
      </header>

      <ol className="guide-steps" aria-label="Guide steps">
        {GUIDE_STEPS.map((s, i) => (
          <li key={s.id}>
            <button
              className={`guide-dot${i === guide.step ? " current" : ""}${checks[i]?.done ? " done" : ""}`}
              onClick={() => void guide.goTo(i)}
              title={`${i + 1}. ${s.title}${checks[i]?.done ? " (done)" : ""}`}
              aria-label={`Step ${i + 1}: ${s.title}${checks[i]?.done ? ", done" : ""}`}
              aria-current={i === guide.step ? "step" : undefined}
            />
          </li>
        ))}
      </ol>

      <div className="guide-body">{step.body}</div>

      {needsProject ? (
        <p className="guide-status muted small">Open or create a project first, and the guide will tick this off when it is done.</p>
      ) : check?.done ? (
        <p className="guide-status done" role="status">
          ✓ Done{check.note ? ` (${check.note})` : ""}
        </p>
      ) : check?.note ? (
        <p className="guide-status muted small" role="status">
          {check.note}
        </p>
      ) : null}

      <div className="guide-actions">
        {!here && (
          <button onClick={() => navigate(step.path)} className={check?.done ? "" : "primary"}>
            {step.pathLabel}
          </button>
        )}
        <span className="spacer" />
        {guide.step > 0 && <button onClick={() => void guide.goTo(guide.step - 1)}>Back</button>}
        {last ? (
          <button className="primary" onClick={() => void guide.finish()}>
            Finish
          </button>
        ) : (
          <button className={check?.done || (!check && here) ? "primary" : ""} onClick={() => void guide.goTo(guide.step + 1)}>
            Next
          </button>
        )}
      </div>
      <div className="guide-foot">
        <small className="muted">
          {doneCount} of {GUIDE_STEPS.filter((s) => s.check).length} checked off
        </small>
        <button className="link small" onClick={() => void guide.skip()}>
          Skip the guide
        </button>
      </div>
    </aside>
  );
}
