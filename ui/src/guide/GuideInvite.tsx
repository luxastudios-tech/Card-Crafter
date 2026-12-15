import { GUIDE_STEPS } from "./steps";
import { useGuide } from "./useGuide";

/** Home's offer of the guide, shown until the user starts it or says no. */
export function GuideInvite() {
  const guide = useGuide();
  if (guide.status !== "new") return null;
  return (
    <section className="panel guide-invite" aria-label="Getting started">
      <div>
        <h2>New to CardForge?</h2>
        <p>
          A short guide walks you through a tiny game of your own in {GUIDE_STEPS.length} steps: a resource, a card type, rules, a few cards, two
          decks and a test match. It stays in a corner while you work, and you can skip it at any point.
        </p>
      </div>
      <div className="actions">
        <button className="primary" onClick={() => void guide.open(0)}>
          Start the guide
        </button>
        <button onClick={() => void guide.skip()}>No thanks</button>
      </div>
    </section>
  );
}

/** A button that opens the guide again, for Home and Settings. */
export function GuideReopenButton({ className }: { className?: string }) {
  const guide = useGuide();
  if (guide.status === "active" || guide.status === "new") return null;
  const resume = guide.status === "skipped" && guide.step > 0;
  return (
    <button className={className} onClick={() => void guide.open(resume ? guide.step : 0)}>
      {resume ? `Resume the getting started guide (step ${guide.step + 1})` : "Open the getting started guide"}
    </button>
  );
}

/** The guide's place in Settings, so it can always be found again. */
export function GuideSettingsSection() {
  const guide = useGuide();
  const words = {
    new: "You haven't started it yet.",
    active: `It is open at step ${guide.step + 1} of ${GUIDE_STEPS.length}.`,
    skipped: "You closed it before the end.",
    finished: "You finished it.",
  }[guide.status];
  return (
    <div className="stack">
      <p className="muted">A short walkthrough that builds a tiny game. {words}</p>
      <div className="actions">
        {guide.status === "active" ? (
          <button onClick={() => void guide.skip()}>Close the guide</button>
        ) : (
          <>
            <button onClick={() => void guide.open(0)}>{guide.status === "new" ? "Start the guide" : "Start the guide from the beginning"}</button>
            {guide.status === "skipped" && guide.step > 0 && <button onClick={() => void guide.open(guide.step)}>Resume at step {guide.step + 1}</button>}
          </>
        )}
      </div>
    </div>
  );
}
