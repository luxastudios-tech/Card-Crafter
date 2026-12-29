// The Player's Puzzles screen: the game's puzzles in order. The next one
// opens once the one before it is solved.
import { useCallback, useEffect, useState } from "react";
import { errorMessage } from "../api/client";
import { Notice } from "../components/ui";
import type { PuzzleHost } from "../puzzles/model";
import { playerApi, type PlayerPuzzle } from "./api";
import { useNewMatch } from "./useNewMatch";

/** The table's side of puzzles in Homebrew Player. */
export const playerPuzzleHost = (playerName: string, leave: () => void): PuzzleHost => ({
  start: (id) => playerApi.startPuzzle(id, playerName),
  solved: async (id) => {
    await playerApi.puzzleSolved();
    const list = await playerApi.puzzles();
    return { next: list[list.findIndex((p) => p.id === id) + 1]?.id ?? null };
  },
  leave,
  leaveLabel: "All puzzles",
});

/** `onPlay`: a puzzle started; show the table. */
export function PlayerPuzzles({ onPlay, playerName = "" }: { onPlay: () => void; playerName?: string }) {
  const { begin, question } = useNewMatch();
  const [list, setList] = useState<PlayerPuzzle[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const load = useCallback(async () => {
    try {
      setList(await playerApi.puzzles());
    } catch (e) {
      setError(errorMessage(e));
    }
  }, []);
  useEffect(() => {
    void load();
  }, [load]);
  const play = async (id: string) => {
    setError(null);
    try {
      if (!(await begin(() => playerApi.startPuzzle(id, playerName)))) return;
      onPlay();
    } catch (e) {
      setError(errorMessage(e));
    }
  };
  if (!list) return <p className="muted">{error ?? "Loading…"}</p>;
  const solved = list.filter((p) => p.solved).length;
  return (
    <div className="stack">
      {question}
      {error && (
        <Notice kind="error" onDismiss={() => setError(null)}>
          {error}
        </Notice>
      )}
      <p>
        {solved === list.length ? "You solved them all." : `${solved} of ${list.length} solved. Win before the turn ends to open the next one.`}
      </p>
      <ol className="puzzle-list" aria-label="Puzzles">
        {list.map((p, i) => (
          <li key={p.id} className={`panel ${p.open ? "" : "locked"}`} aria-label={p.name}>
            <span className="puzzle-number" aria-hidden="true">
              {p.solved ? "✓" : i + 1}
            </span>
            <div className="grow stack tight">
              <strong>{p.name}</strong>
              {p.open && p.text && <span className="puzzle-text">{p.text}</span>}
              {!p.open && <small className="muted">Solve the one before it first.</small>}
            </div>
            <button type="button" className={p.solved ? undefined : "primary"} disabled={!p.open} onClick={() => void play(p.id)}>
              {p.solved ? "Play again" : "Play"}
            </button>
          </li>
        ))}
      </ol>
    </div>
  );
}
