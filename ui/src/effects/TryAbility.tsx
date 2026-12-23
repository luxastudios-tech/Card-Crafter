// "Try it here": runs one ability of the card being edited on a pretend board
// (`engine::try_ability` in the core) and shows the board before and after.
// Each answer to a choice runs it again from the start with the answers so
// far, so the card, the project and matches are never touched.
import { useRef, useState } from "react";
import { errorMessage } from "../api/client";
import type { SetupSnapshot } from "../api/types";
import { Notice } from "../components/ui";
import { ChoicePanel } from "../routes/TestBench";
import { BoardDiff, fieldNames } from "./BoardDiff";
import { useEditedCard } from "./checker";
import { rulesApi, type AbilityTrial, type TryAbilityAsk } from "./rulesApi";

const newSeed = () => Math.floor(Math.random() * 2 ** 31);

export function TryAbility({ id, snap }: { id: string; snap: SetupSnapshot }) {
  const edited = useEditedCard();
  const [ask, setAsk] = useState<TryAbilityAsk | null>(null);
  const [trial, setTrial] = useState<AbilityTrial | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [picked, setPicked] = useState<Set<number>>(new Set());
  const latest = useRef(0);
  if (!edited) return null;

  const run = async (next: TryAbilityAsk) => {
    const n = ++latest.current;
    setBusy(true);
    setError(null);
    setPicked(new Set());
    try {
      const t = await rulesApi.tryAbility(next);
      if (n !== latest.current) return;
      setAsk(next);
      setTrial(t);
    } catch (e) {
      if (n !== latest.current) return;
      setTrial(null);
      setError(errorMessage(e));
    } finally {
      if (n === latest.current) setBusy(false);
    }
  };
  const start = (seed: number, anyway = false) => void run({ card: edited.draft, back: edited.back, ability: id, seed, answers: [], anyway });
  const choice = trial?.after.choice;
  const changed = trial && ask && ask.card !== edited.draft;

  return (
    <section className="try-ability" aria-label="Try it here">
      <div className="row wrap">
        <button type="button" disabled={busy} onClick={() => start(newSeed())}>
          {trial ? "Try it again" : "Try it here"}
        </button>
        {trial && ask && ask.answers.length > 0 && (
          <button type="button" disabled={busy} title="The same cards and dice, with other choices" onClick={() => void run({ ...ask, answers: [] })}>
            Choose again
          </button>
        )}
        {trial && (
          <button type="button" className="link" onClick={() => setTrial(null)}>
            Close
          </button>
        )}
        <span className="muted small">{changed ? "The card has changed since. Try it again to see the difference." : "Runs it on a pretend board with some of your cards. Costs are not paid, and nothing is saved."}</span>
      </div>
      {error && <Notice kind="error">{error}</Notice>}
      {trial && ask && (
        <div aria-live="polite">
          {trial.blocked && (
            <p className="small">
              <span className="warning-text">Nothing would happen on this board: {trial.blocked}.</span>{" "}
              <button type="button" className="link" disabled={busy} onClick={() => start(ask.seed, true)}>
                Run it anyway
              </button>
            </p>
          )}
          {choice && (
            <ChoicePanel
              view={trial.after}
              picked={picked}
              setPicked={setPicked}
              noTable
              act={(c) => {
                if (c.type === "choose" && !busy) void run({ ...ask, answers: [...ask.answers, c.options] });
              }}
            />
          )}
          {trial.happened.length > 0 && (
            <ul className="small try-happened" aria-label="What happened">
              {trial.happened.map((t, i) => (
                <li key={i}>{t}</li>
              ))}
            </ul>
          )}
          {!trial.blocked && !choice && trial.happened.length === 0 && <p className="muted small">It ran. Anything it changed is marked below.</p>}
          {!trial.blocked && <BoardDiff brief before={trial.before} after={trial.after} names={fieldNames(snap)} />}
        </div>
      )}
    </section>
  );
}
