// Runs the project's card tests in the background after changes, and says so
// when one starts to give another result.
import { useEffect } from "react";
import { Link, useLocation } from "react-router-dom";
import { onGameChanged } from "../api/client";
import { onOtherWindow } from "../studio/windows";
import { useApp } from "../state/AppContext";
import { autoRun, dismissBroken, failing, runCardTests, showCardTestsOf, useCardTests } from "./model";

/** Changes often come in bursts; the tests wait for a quiet moment. */
const WAIT_MS = 1500;

export function CardTestWatcher() {
  const { project } = useApp();
  const id = project?.summary.id;
  const { broken } = useCardTests();
  const { pathname } = useLocation();
  const onScreen = pathname === "/card-tests";

  useEffect(() => {
    showCardTestsOf(id ?? null);
    if (!id) return;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const soon = () => {
      clearTimeout(timer);
      if (autoRun()) timer = setTimeout(() => void runCardTests(), WAIT_MS);
    };
    soon();
    const stop = onGameChanged(soon);
    // A card changed in another window counts here too.
    const stopOther = onOtherWindow((c) => c === "data" && soon());
    return () => {
      stop();
      stopOther();
      clearTimeout(timer);
    };
  }, [id]);
  // The screen itself shows what changed.
  useEffect(() => {
    if (onScreen && broken.length > 0) dismissBroken();
  }, [onScreen, broken.length]);

  if (onScreen || broken.length === 0) return null;
  const [one] = broken;
  return (
    <div className="card-test-toast panel" role="status" aria-label="Card tests">
      <strong>{broken.length === 1 ? `Card test “${one.name}” has a new result` : `${broken.length} card tests have a new result`}</strong>
      <span className="small">{broken.length === 1 ? one.messages[0] : broken.map((r) => r.name).join(", ")}</span>
      <div className="row">
        <Link to="/card-tests">See what changed</Link>
        <button type="button" className="link" onClick={dismissBroken}>
          Dismiss
        </button>
      </div>
    </div>
  );
}

/** The sidebar's count of tests that no longer give their recorded result. */
export function CardTestCount() {
  const n = (useCardTests().results ?? []).filter(failing).length;
  if (n === 0) return null;
  return (
    <span className="badge bad" title={`${n} ${n === 1 ? "test gives" : "tests give"} a different result`}>
      {n}
    </span>
  );
}
