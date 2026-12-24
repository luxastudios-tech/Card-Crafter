// "Try as a player": opens the saved game in a Homebrew Player of its own,
// as a new or a rich player, on any day.
import { useState } from "react";
import { api, errorMessage } from "../api/client";
import { Modal, Notice } from "../components/ui";
import { today } from "../shop/dates";

export function PreviewButton({ day, unsaved, label = "Try as a player" }: { /** The day to begin with. */ day?: string; unsaved?: boolean; label?: string }) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button type="button" onClick={() => setOpen(true)}>
        {label}
      </button>
      {open && <PreviewDialog day={day} unsaved={unsaved} onClose={() => setOpen(false)} />}
    </>
  );
}

function PreviewDialog({ day: first, unsaved, onClose }: { day?: string; unsaved?: boolean; onClose: () => void }) {
  const [persona, setPersona] = useState<"new" | "rich">("new");
  const [day, setDay] = useState(first || today());
  const [busy, setBusy] = useState(false);
  const [status, setStatus] = useState<{ kind: "error" | "success"; text: string } | null>(null);
  const start = async () => {
    setBusy(true);
    setStatus(null);
    try {
      await api.previewAsPlayer({ persona, day: day === today() ? "" : day });
      setStatus({ kind: "success", text: "The game opens in its own window. Nothing you do there touches your project or your own games, and it is gone when you close it." });
    } catch (e) {
      setStatus({ kind: "error", text: errorMessage(e) });
    } finally {
      setBusy(false);
    }
  };
  return (
    <Modal title="Try as a player" onClose={onClose}>
      <div className="stack">
        <p>Play the whole game as someone who just got it, without publishing it. You can change the player and the day there too.</p>
        {unsaved && <Notice kind="warning">Changes you have not saved are not in it.</Notice>}
        <fieldset className="stack tight">
          <legend>Who plays</legend>
          <label className="check">
            <input type="radio" name="persona" checked={persona === "new"} onChange={() => setPersona("new")} />A new player, who starts from nothing
          </label>
          <label className="check">
            <input type="radio" name="persona" checked={persona === "rich"} onChange={() => setPersona("rich")} />A rich player, with plenty of every currency
          </label>
        </fieldset>
        <div className="row">
          <label>
            Day
            <input type="date" value={day} onChange={(e) => setDay(e.target.value)} />
          </label>
          {day !== today() && (
            <button type="button" onClick={() => setDay(today())}>
              Today
            </button>
          )}
        </div>
        {status && <Notice kind={status.kind}>{status.text}</Notice>}
        <div className="modal-actions">
          <button type="button" onClick={onClose}>
            Close
          </button>
          <button type="button" className="primary" disabled={busy || !day} onClick={() => void start()}>
            {busy ? "Building the game…" : "Open the game"}
          </button>
        </div>
      </div>
    </Modal>
  );
}
