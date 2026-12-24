// Shown only when Homebrew opened this Player to try a game: who is playing
// and on which day. Changing either starts the game's screens anew.
import { useState } from "react";
import { errorMessage } from "../api/client";
import { setAhead, today } from "../shop/dates";
import { playerApi, type Persona, type PreviewInfo } from "./api";

export function PreviewBar({ info, onChange }: { info: PreviewInfo; onChange: (i: PreviewInfo) => void }) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const set = async (change: { day?: string; persona?: Persona }) => {
    setBusy(true);
    setError(null);
    try {
      const next = await playerApi.previewSet(change);
      setAhead(next.ahead);
      onChange(next);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  const move = (days: number) => {
    const d = new Date(`${info.day}T12:00:00`);
    d.setDate(d.getDate() + days);
    void set({ day: today(d) });
  };
  return (
    <aside className="preview-bar" aria-label="Preview">
      <strong>Preview</strong>
      <button type="button" className="small" disabled={busy} onClick={() => void set({ persona: "new" })}>
        Start as a new player
      </button>
      <button type="button" className="small" disabled={busy} onClick={() => void set({ persona: "rich" })}>
        Get rich
      </button>
      <label>
        Day
        <input type="date" value={info.day} disabled={busy} onChange={(e) => e.target.value && void set({ day: e.target.value })} />
      </label>
      <button type="button" className="small" disabled={busy} onClick={() => move(1)}>
        Next day
      </button>
      {info.ahead !== 0 && (
        <button type="button" className="small" disabled={busy} onClick={() => void set({ day: "" })}>
          Today
        </button>
      )}
      {error && <span className="danger-text">{error}</span>}
    </aside>
  );
}
