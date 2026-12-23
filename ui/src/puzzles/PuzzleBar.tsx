// Shown above the game table while a puzzle is played: what to do, a hint
// when asked, and the result once the turn is over.
import { useEffect, useState } from "react";
import { errorMessage } from "../api/client";
import { Notice } from "../components/ui";
import type { PuzzleHost, PuzzleView } from "./model";

export function PuzzleBar({ puzzle, host, busy, onStart }: { puzzle: PuzzleView; host: PuzzleHost; busy: boolean; onStart: (id: string) => void }) {
  const [hint, setHint] = useState(false);
  const [next, setNext] = useState<string | null>(null);
  const [kept, setKept] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const solved = puzzle.state === "solved";
  useEffect(() => setHint(false), [puzzle.id]);
  useEffect(() => {
    setNext(null);
    setKept(false);
    setError(null);
    if (!solved || !host.solved) return;
    let live = true;
    host.solved(puzzle.id).then(
      (r) => live && setNext(r.next),
      (e) => live && setError(errorMessage(e)),
    );
    return () => {
      live = false;
    };
  }, [puzzle.id, solved]);
  const again = (label: string, primary: boolean) => (
    <button type="button" className={primary ? "primary" : undefined} disabled={busy} onClick={() => onStart(puzzle.id)}>
      {label}
    </button>
  );
  return (
    <section className={`panel puzzle-bar ${puzzle.state}`} aria-label="Puzzle">
      <div className="row wrap">
        <strong>{puzzle.name}</strong>
        <span className="puzzle-goal" role="status">
          {puzzle.state === "playing" ? "Win before this turn ends." : solved ? "Solved!" : "Not this time: the turn is over."}
        </span>
        <span className="spacer" />
        {puzzle.hint && puzzle.state !== "solved" && !hint && (
          <button type="button" onClick={() => setHint(true)}>
            Show a hint
          </button>
        )}
        {solved && host.keep && !kept && (
          <button
            type="button"
            className="primary"
            onClick={() => {
              setError(null);
              host.keep!().then(
                () => setKept(true),
                (e) => setError(errorMessage(e)),
              );
            }}
          >
            Use this as the solution
          </button>
        )}
        {next && (
          <button type="button" className="primary" disabled={busy} onClick={() => onStart(next)}>
            Next puzzle
          </button>
        )}
        {again(puzzle.state === "playing" ? "Start over" : solved ? "Play it again" : "Try again", puzzle.state === "failed")}
        <button type="button" disabled={busy} onClick={() => host.leave(puzzle.id)}>
          {host.leaveLabel}
        </button>
      </div>
      {puzzle.text && <p className="puzzle-text">{puzzle.text}</p>}
      {hint && puzzle.hint && (
        <p className="puzzle-text">
          <strong>Hint:</strong> {puzzle.hint}
        </p>
      )}
      {kept && <Notice kind="success">Kept. The puzzle counts as solvable with these moves.</Notice>}
      {error && <Notice kind="error">{error}</Notice>}
    </section>
  );
}
