// The puzzle part of the scenario editor: make the board a puzzle, write a
// hint, and find out whether it can be solved.
import { useCallback, useEffect, useState } from "react";
import { useNavigate } from "react-router-dom";
import { errorMessage } from "../api/client";
import { Notice, Section } from "../components/ui";
import type { ScenarioData } from "../scenarios/model";
import type { BenchArrival } from "../table/matchTools";
import { STATE_TEXT, puzzleApi, type PuzzleCheck, type PuzzleStatus } from "./model";

/** `save`: keep the changes first; false when that failed. `savedAs`: the saved scenario, to notice when it changes. */
export function PuzzleSection({ id, data, savedAs, readOnly, ready, save, onChange }: { id: string; data: ScenarioData; savedAs: ScenarioData; readOnly: boolean; ready: boolean; save: () => Promise<boolean>; onChange: (d: ScenarioData) => void }) {
  const navigate = useNavigate();
  const [state, setState] = useState<PuzzleStatus["state"] | null>(null);
  const [found, setFound] = useState<PuzzleCheck | null>(null);
  const [checking, setChecking] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const on = !!data.puzzle;
  const savedOn = !!savedAs.puzzle;

  const refresh = useCallback(async () => {
    try {
      setState((await puzzleApi.statuses()).find((p) => p.id === id)?.state ?? null);
    } catch (e) {
      setState(null);
      setError(errorMessage(e));
    }
  }, [id]);
  useEffect(() => {
    if (savedOn) void refresh();
    else setState(null);
  }, [savedAs, savedOn, refresh]);
  // What was found belongs to the board as it was then.
  useEffect(() => setFound(null), [data]);

  const act = async (f: () => Promise<void>) => {
    setError(null);
    try {
      await f();
    } catch (e) {
      setError(errorMessage(e));
    }
  };
  const check = () =>
    act(async () => {
      if (!(await save())) return;
      setChecking(true);
      try {
        setFound(await puzzleApi.check(id));
        await refresh();
      } finally {
        setChecking(false);
      }
    });
  const play = () =>
    act(async () => {
      if (!(await save())) return;
      await puzzleApi.start(id);
      navigate("/game");
    });
  const watch = () =>
    act(async () => {
      const v = await puzzleApi.openSolution(id, { type: "developer" });
      navigate("/bench", { state: { step: 0, message: v.error } satisfies BenchArrival });
    });

  return (
    <Section title="Puzzle">
      <label className="check">
        <input
          type="checkbox"
          checked={on}
          disabled={readOnly}
          onChange={(e) => {
            if (!e.target.checked) onChange({ ...data, puzzle: undefined });
            // Everyone meets the same board, so no saved decks.
            else onChange({ ...data, puzzle: {}, players: data.players?.map((p) => ({ ...p, deckId: undefined })) });
          }}
        />
        Players solve this board: win before the turn ends
      </label>
      {on && (
        <>
          <p className="muted small">The player whose turn it is solves it; the computer plays the others. Puzzles come with the published game, and players solve them in the order of your scenario list. Only cards you place are in the decks, and luck falls the same way every time.</p>
          <label>
            Hint
            <textarea aria-label="Hint" rows={2} maxLength={1000} value={data.puzzle?.hint ?? ""} disabled={readOnly} placeholder="Shown when the player asks for it" onChange={(e) => onChange({ ...data, puzzle: { ...data.puzzle, hint: e.target.value } })} />
          </label>
          <div className="row wrap">
            <button type="button" className="primary" disabled={!ready || checking || readOnly} onClick={() => void check()}>
              {checking ? "Looking for a solution…" : "Check it can be solved"}
            </button>
            <button type="button" disabled={!ready || checking} onClick={() => void play()}>
              Play it
            </button>
            {(state === "solvable" || state === "broken") && (
              <button type="button" disabled={checking} onClick={() => void watch()}>
                Watch the solution
              </button>
            )}
            {state && !checking && <span className={`badge ${state === "solvable" ? "good" : "warning"}`}>{STATE_TEXT[state]}</span>}
          </div>
          {error && <Notice kind="error">{error}</Notice>}
          {found && <Found found={found} state={state} />}
        </>
      )}
    </Section>
  );
}

function Found({ found, state }: { found: PuzzleCheck; state: PuzzleStatus["state"] | null }) {
  if (found.verdict === "solved")
    return (
      <Notice kind="success">
        It can be solved, whatever the other player answers:
        <ol className="puzzle-moves" aria-label="Solution">
          {found.moves.map((m, i) => (
            <li key={i}>{m}</li>
          ))}
        </ol>
        {found.luck && <p>This solution goes through a random result. It falls the same way every time, but a player cannot know that beforehand.</p>}
      </Notice>
    );
  const kept = state === "solvable" ? " The solution you kept still works, so the puzzle is fine." : " If you know a way, press Play it, win, and keep your moves as the solution.";
  return (
    <Notice kind={state === "solvable" ? "info" : "warning"}>
      {found.verdict === "noSolution" ? `Homebrew tried ${found.tried.toLocaleString()} moves and found no way to win this turn.` : `Homebrew looked at ${found.tried.toLocaleString()} moves and ran out of time before trying everything.`}
      {kept}
    </Notice>
  );
}
