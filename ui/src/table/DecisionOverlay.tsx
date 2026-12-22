import { useEffect, useRef, useState, type ReactNode } from "react";
import type { SetupSnapshot } from "../api/types";

/** Seconds a decision gets by default when the rules do not say. */
export const DEFAULT_DECISION_SECONDS = 5;

/** The rules' time limit for a decision, in seconds (0: none). */
export const decisionSeconds = (snap: Pick<SetupSnapshot, "rules">) => snap.rules.turn.decisionSeconds ?? DEFAULT_DECISION_SECONDS;

/**
 * A decision in the middle of the screen: the rest of the screen dims until
 * it is answered (cards on the table can still be clicked to pick them).
 * With `seconds` above 0 a countdown runs, and `onTimeout` is called once
 * when it reaches 0; `decisionKey` restarts it for a new decision.
 */
export function DecisionOverlay({ title, seconds, paused, decisionKey, onTimeout, children }: { title: string; seconds: number; paused?: boolean; decisionKey: string; onTimeout: () => void; children: ReactNode }) {
  return (
    <div className="decision-overlay" role="dialog" aria-modal="false" aria-label={title}>
      <div className="decision-box">
        {seconds > 0 && <DecisionTimer key={decisionKey} seconds={seconds} paused={!!paused} onTimeout={onTimeout} />}
        {children}
      </div>
    </div>
  );
}

function DecisionTimer({ seconds, paused, onTimeout }: { seconds: number; paused: boolean; onTimeout: () => void }) {
  const [left, setLeft] = useState(seconds * 1000);
  const fired = useRef(false);
  const timeout = useRef(onTimeout);
  timeout.current = onTimeout;
  useEffect(() => {
    if (paused || fired.current) return;
    const step = 100;
    const t = window.setInterval(() => {
      setLeft((l) => {
        const next = Math.max(0, l - step);
        if (next === 0 && !fired.current) {
          fired.current = true;
          // Answer after this render, not inside the state update.
          window.setTimeout(() => timeout.current(), 0);
        }
        return next;
      });
    }, step);
    return () => window.clearInterval(t);
  }, [paused]);
  const shown = Math.ceil(left / 1000);
  const urgent = left <= Math.min(3000, seconds * 400);
  return (
    <div className={`decision-timer${urgent ? " urgent" : ""}`}>
      <div className="decision-timer-bar" style={{ width: `${(left / (seconds * 1000)) * 100}%` }} />
      <span role="timer" aria-label="Time left to decide">
        {paused ? "Paused" : `${shown}s`}
      </span>
    </div>
  );
}
