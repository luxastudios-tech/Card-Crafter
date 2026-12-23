// "Report" in a tester version of a game: a note for the creator, saved as
// a file together with a replay of the match being played.
import { useEffect, useState } from "react";
import { api, errorMessage } from "../api/client";
import { dialogs } from "../api/dialogs";
import { Modal, Notice } from "../components/ui";
import { playerApi, type InstalledGame } from "./api";

const fileName = (game: InstalledGame) => {
  const slug = game.name.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "") || "game";
  return `report-${slug}-${new Date().toISOString().slice(0, 16).replace(/[-:]/g, "").replace("T", "-")}.cfreport`;
};

function ReportForm({ game, onClose, onSaved }: { game: InstalledGame; onClose: () => void; onSaved: (path: string) => void }) {
  const [note, setNote] = useState("");
  const [name, setName] = useState("");
  /** Null while it is not known yet. */
  const [playing, setPlaying] = useState<boolean | null>(null);
  const [withMatch, setWithMatch] = useState(true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    api.tableMatchView({ type: "player", player: 0 }).then(
      (v) => setPlaying(v !== null),
      () => setPlaying(false),
    );
    playerApi.profile().then(
      (p) => setName((n) => n || p.name || ""),
      () => {},
    );
  }, []);
  const save = async () => {
    setBusy(true);
    setError(null);
    try {
      const dest = await dialogs.saveReport(fileName(game));
      if (dest) onSaved(await playerApi.writeReport(name, note, withMatch && !!playing, dest));
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <Modal title="Report to the creator" onClose={onClose}>
      <form
        className="stack"
        onSubmit={(e) => {
          e.preventDefault();
          void save();
        }}
      >
        <label>
          What happened?
          <textarea rows={5} maxLength={2000} value={note} placeholder="What went wrong, or what could be better?" onChange={(e) => setNote(e.target.value)} />
        </label>
        <label>
          Your name
          <input value={name} maxLength={60} placeholder="Leave it empty to stay anonymous" onChange={(e) => setName(e.target.value)} />
        </label>
        {playing ? (
          <label className="check">
            <input type="checkbox" checked={withMatch} onChange={(e) => setWithMatch(e.target.checked)} />
            Add a replay of this match (both players' names, decks and moves)
          </label>
        ) : (
          playing === false && <p className="small muted">You are not in a match now, so the report has no replay.</p>
        )}
        <p className="small muted">This saves a file on your computer. Nothing is sent: pass the file on to whoever gave you the game.</p>
        {error && <Notice kind="error">{error}</Notice>}
        <div className="modal-actions">
          <button type="button" onClick={onClose}>
            Cancel
          </button>
          <button type="submit" className="primary" disabled={busy || playing === null || !note.trim()}>
            Save report…
          </button>
        </div>
      </form>
    </Modal>
  );
}

export function ReportButton({ game }: { game: InstalledGame }) {
  const [open, setOpen] = useState(false);
  const [saved, setSaved] = useState<string | null>(null);
  return (
    <>
      {!open && (
        <button type="button" className="report-button" title={`Tester version ${game.version}: tell the creator what you found`} onClick={() => (setSaved(null), setOpen(true))}>
          Report
        </button>
      )}
      {saved && (
        <div className="report-saved">
          <Notice kind="success" onDismiss={() => setSaved(null)}>
            Saved to {saved}. Send that file to whoever gave you the game.
          </Notice>
        </div>
      )}
      {open && (
        <ReportForm
          game={game}
          onClose={() => setOpen(false)}
          onSaved={(path) => {
            setOpen(false);
            setSaved(path);
          }}
        />
      )}
    </>
  );
}
