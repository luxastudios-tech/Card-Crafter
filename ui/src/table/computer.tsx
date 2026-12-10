// The computer opponent on screen: a level picker, a hook that lets the
// computer move whenever a computer seat must act, and a small status line.
// All thinking happens in the engine (`engine::ai`); the screen only asks
// for the next move, one at a time, so every move shows up on the table.
import { useEffect } from "react";
import type { AiLevel, BenchView } from "../api/types";

export const AI_LEVELS: { id: AiLevel; name: string; help: string }[] = [
  { id: "easy", name: "Easy", help: "Looks one move ahead and plays loosely, with the odd mistake." },
  { id: "normal", name: "Normal", help: "Plans its turn like a careful person and expects your best blocks and answers." },
];

/** A saved level from an older version: Medium and Hard are both Normal now. */
export const asAiLevel = (x: unknown): AiLevel | "" => (x === "easy" ? "easy" : x === "normal" || x === "medium" || x === "hard" ? "normal" : "");

export const levelName = (l: AiLevel) => AI_LEVELS.find((x) => x.id === l)?.name ?? l;

/** Pause between computer moves, so each one can be followed on the table. */
export const AI_DELAY_MS = 650;

/**
 * Ask the computer for its next move whenever it has to act and nothing is
 * running. `step` sends one `aiStep`; the new view comes back through the
 * screen's usual update, which runs this again until a person must act.
 */
export function useComputerTurns(table: BenchView | null, busy: boolean, paused: boolean, step: () => void, delay?: number) {
  const due = !!table && !!table.aiToAct && !busy && !paused && table.view.status.type !== "finished";
  // The engine suggests a pause that suits the last move (quick after making
  // mana, longer after playing a card).
  const wait = delay ?? table?.aiPauseMs ?? AI_DELAY_MS;
  useEffect(() => {
    if (!due) return;
    const t = window.setTimeout(step, wait);
    return () => window.clearTimeout(t);
    // The view's version changes with every accepted command.
  }, [due, table?.view.version, table?.commands]);
}

/** "Computer (Normal) is thinking…" and the computer's last move. */
export function ComputerStatus({ table, busy, name, failed, onRetry }: { table: BenchView; busy: boolean; name: (p: number) => string; failed?: boolean; onRetry?: () => void }) {
  if (!table.ai || table.ai.length === 0) return null;
  const finished = table.view.status.type === "finished";
  const acting = table.ai.find((a) => a.player === table.toAct);
  // After a failed computer move the screen stops asking; offer to try again.
  const stuck = !finished && table.aiToAct && !busy && failed && onRetry;
  return (
    <div className="computer-status small" role="status" aria-live="polite">
      {!finished && table.aiToAct && acting ? (
        <span className="badge">
          {name(acting.player)} ({acting.name ?? levelName(acting.level)}) is {busy ? "thinking…" : stuck ? "waiting" : "about to move…"}
        </span>
      ) : null}
      {stuck && (
        <button type="button" className="small" onClick={onRetry}>
          Let the computer try again
        </button>
      )}
      {table.aiNote && <span className="muted"> Last computer move: {table.aiNote}</span>}
      {table.aiWeighed && table.aiWeighed.length > 0 && (
        <span className="muted" title="How much worse each looked than the move it made, in cards">
          {" "}
          Also weighed: {table.aiWeighed.join(", ")}
        </span>
      )}
    </div>
  );
}

/** What the computer read from the rules, for the curious (and for testing rules). */
export function ComputerStudy({ table }: { table: BenchView }) {
  if (!table.ai || table.ai.length === 0) return null;
  return (
    <details className="panel small computer-study">
      <summary>What the computer read from the rules</summary>
      {table.ai.map((a) => (
        <div key={a.player}>
          <strong>
            Player {a.player + 1} ({a.name ?? levelName(a.level)})
          </strong>
          <ul className="plain-list">
            {a.study.map((line, i) => (
              <li key={i}>{line}</li>
            ))}
          </ul>
        </div>
      ))}
    </details>
  );
}

/** Pick who plays a seat: a person, or the computer at a level. */
export function OpponentPicker({ label, value, onChange }: { label: string; value: AiLevel | ""; onChange: (v: AiLevel | "") => void }) {
  const help = AI_LEVELS.find((l) => l.id === value)?.help;
  return (
    <label title={help}>
      {label}
      <select aria-label={label} value={value} onChange={(e) => onChange(e.target.value as AiLevel | "")}>
        <option value="">A person</option>
        {AI_LEVELS.map((l) => (
          <option key={l.id} value={l.id}>
            Computer ({l.name})
          </option>
        ))}
      </select>
    </label>
  );
}
