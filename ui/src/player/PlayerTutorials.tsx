// The Player's Tutorial screen, and the offer a game makes once to a new
// player.
import { useCallback, useEffect, useState } from "react";
import { errorMessage } from "../api/client";
import { Modal, Notice } from "../components/ui";
import type { TutorialHost } from "../tutorials/model";
import { playerApi, type PlayerTutorial } from "./api";

/** The table's side of tutorials in Homebrew Player. */
export const playerTutorialHost = (playerName: string, leave: () => void): TutorialHost => ({
  start: (id) => playerApi.startTutorial(id, playerName),
  next: (viewer) => playerApi.tutorialNext(viewer),
  done: async (id) => {
    await playerApi.tutorialDone();
    const { tutorials } = await playerApi.tutorials();
    return { next: tutorials[tutorials.findIndex((t) => t.id === id) + 1]?.id ?? null };
  },
  leave,
  leaveLabel: "Leave the tutorial",
});

/** `onPlay`: a tutorial started; show the table. */
export function PlayerTutorials({ onPlay, playerName = "" }: { onPlay: () => void; playerName?: string }) {
  const [list, setList] = useState<PlayerTutorial[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const load = useCallback(async () => {
    try {
      setList((await playerApi.tutorials()).tutorials);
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
      await playerApi.startTutorial(id, playerName);
      onPlay();
    } catch (e) {
      setError(errorMessage(e));
    }
  };
  if (!list) return <p className="muted">{error ?? "Loading…"}</p>;
  return (
    <div className="stack">
      {error && (
        <Notice kind="error" onDismiss={() => setError(null)}>
          {error}
        </Notice>
      )}
      <ol className="puzzle-list" aria-label="Tutorials">
        {list.map((t, i) => (
          <li key={t.id} className="panel" aria-label={t.name}>
            <span className="puzzle-number" aria-hidden="true">
              {t.done ? "✓" : i + 1}
            </span>
            <div className="grow stack tight">
              <strong>{t.name}</strong>
              {t.text && <span className="puzzle-text">{t.text}</span>}
            </div>
            <button type="button" className={t.done ? undefined : "primary"} onClick={() => void play(t.id)}>
              {t.done ? "Play again" : "Start"}
            </button>
          </li>
        ))}
      </ol>
    </div>
  );
}

/** Asks a new player once whether they want to learn the game. Shows nothing otherwise. */
export function TutorialOffer({ gameName, playerName = "", onPlay }: { gameName: string; playerName?: string; onPlay: () => void }) {
  const [first, setFirst] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    playerApi.tutorials().then(
      (t) => live && t?.offer && setFirst(t.tutorials[0]?.id ?? null),
      // Not being asked is no reason to stop anyone from playing.
      () => undefined,
    );
    return () => {
      live = false;
    };
  }, []);
  if (!first) return null;
  const answer = async (yes: boolean) => {
    setError(null);
    try {
      await playerApi.tutorialOffered();
      if (yes) {
        await playerApi.startTutorial(first, playerName);
        onPlay();
      }
      setFirst(null);
    } catch (e) {
      setError(errorMessage(e));
    }
  };
  return (
    <Modal title={`New to ${gameName}?`} onClose={() => void answer(false)}>
      <p>A short tutorial shows you how to play. You can also start it later from the menu.</p>
      {error && <Notice kind="error">{error}</Notice>}
      <div className="modal-actions">
        <button type="button" onClick={() => void answer(false)}>
          Skip
        </button>
        <button type="button" className="primary" onClick={() => void answer(true)}>
          Start the tutorial
        </button>
      </div>
    </Modal>
  );
}
