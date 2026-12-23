// "Save as card test" on the test bench: which moves to remember, and a name.
import { useState } from "react";
import { errorMessage } from "../api/client";
import { Notice } from "../components/ui";
import { cardTestApi, runCardTests } from "./model";

export interface TestStep {
  /** The command's type. */
  kind: string;
  text: string;
}

/** The last move that plays or uses a card, which a test is most often about. */
export function likelyStart(steps: TestStep[], to: number): number {
  for (let i = to - 1; i >= 0; i--) if (steps[i].kind === "playCard" || steps[i].kind === "activate") return i;
  return Math.max(0, to - 1);
}

export function SaveCardTest({ steps, to, onClose, onSaved }: { steps: TestStep[]; to: number; onClose: () => void; onSaved: (name: string) => void }) {
  const [from, setFrom] = useState(() => likelyStart(steps, to));
  const [name, setName] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const save = async () => {
    setBusy(true);
    setError(null);
    try {
      await cardTestApi.save(name.trim(), from, to);
      void runCardTests();
      onSaved(name.trim());
    } catch (e) {
      setError(errorMessage(e));
      setBusy(false);
    }
  };
  return (
    <form
      className="panel stack"
      aria-label="Save as card test"
      onSubmit={(e) => {
        e.preventDefault();
        void save();
      }}
    >
      <div className="row wrap">
        <label className="grow">
          What should happen
          <input autoFocus maxLength={80} value={name} placeholder="e.g. Frost Bolt freezes its target" onChange={(e) => setName(e.target.value)} />
        </label>
        <label className="grow">
          First move of the test
          <select value={from} onChange={(e) => setFrom(Number(e.target.value))}>
            {steps.slice(0, to).map((s, i) => (
              <option key={i} value={i}>
                {i + 1}. {s.text}
              </option>
            ))}
          </select>
        </label>
        <button type="submit" className="primary" disabled={busy || !name.trim()}>
          Save
        </button>
        <button type="button" onClick={onClose}>
          Cancel
        </button>
      </div>
      <span className="muted small">
        Plays {to - from === 1 ? "this move" : `these ${to - from} moves`} again on the same board after every change to your game, and tells you if the board ends up different from what you see now.
      </span>
      {error && <Notice kind="error">{error}</Notice>}
    </form>
  );
}
