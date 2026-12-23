// On the test bench while a tutorial's steps are recorded.
import { useState } from "react";
import { useNavigate } from "react-router-dom";
import { errorMessage } from "../api/client";
import { Notice } from "../components/ui";
import { tutorialApi } from "./model";

/** `moves`: commands played so far; `disabled`: looking back, or busy. */
export function RecordingBar({ id, moves, disabled }: { id: string; moves: number; disabled: boolean }) {
  const navigate = useNavigate();
  const [error, setError] = useState<string | null>(null);
  const keep = async () => {
    setError(null);
    try {
      await tutorialApi.keepMoves();
      navigate(`/scenarios/${id}`);
    } catch (e) {
      setError(errorMessage(e));
    }
  };
  return (
    <section className="panel tutorial-bar" aria-label="Recording a tutorial">
      <div className="row wrap">
        <strong>Recording a tutorial</strong>
        <span className="grow">Play what you want to teach. Player 1's moves become the steps, and the other side's moves what the opponent does. Undo takes a move back.</span>
        <button type="button" className="primary" disabled={disabled || moves === 0} onClick={() => void keep()}>
          Use these moves as the steps
        </button>
        <button type="button" onClick={() => navigate(`/scenarios/${id}`)}>
          Back to the tutorial
        </button>
      </div>
      {error && <Notice kind="error">{error}</Notice>}
    </section>
  );
}
