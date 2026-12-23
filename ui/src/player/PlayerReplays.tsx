// The Player's Replays screen: the last matches and the ones the player
// keeps, to watch again and to share as a file.
import { useCallback, useEffect, useState } from "react";
import { errorMessage } from "../api/client";
import { dialogs } from "../api/dialogs";
import { ConfirmDialog, Notice, formatDate } from "../components/ui";
import { playerName } from "../routes/TestBench";
import { ReplayTheater } from "../theater/ReplayTheater";
import type { TheaterSource } from "../theater/model";
import { playerApi, type KeptReplay } from "./api";

const nameOf = (r: KeptReplay, p: number) => r.players[p] || playerName(p);
const titleOf = (r: KeptReplay) => r.players.map((_, p) => nameOf(r, p)).join(" vs ");
const fileName = (r: KeptReplay) => `${titleOf(r)}, turn ${r.turns}`.replace(/[\\/:*?"<>|]+/g, "_") + ".cfreplay";

export function PlayerReplays({ gameId }: { gameId: string }) {
  const [list, setList] = useState<KeptReplay[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState<string | null>(null);
  const [watching, setWatching] = useState<{ source: TheaterSource; title: string } | null>(null);
  const [deleting, setDeleting] = useState<KeptReplay | null>(null);
  const load = useCallback(async () => {
    try {
      setList(await playerApi.replays());
    } catch (e) {
      setError(errorMessage(e));
    }
  }, []);
  useEffect(() => {
    void load();
  }, [load]);
  const run = async (f: () => Promise<unknown>) => {
    setError(null);
    setSaved(null);
    try {
      await f();
    } catch (e) {
      setError(errorMessage(e));
    }
  };
  const openFile = () =>
    run(async () => {
      const path = await dialogs.pickReplay();
      if (path) setWatching({ source: { type: "shared", path }, title: "Shared replay" });
    });
  const share = (r: KeptReplay) =>
    run(async () => {
      const dest = await dialogs.saveReplay(fileName(r));
      if (dest) setSaved(await playerApi.shareReplay(r.file, dest));
    });
  if (!list) return <p className="muted">{error ?? "Loading…"}</p>;
  return (
    <div className="stack">
      {error && (
        <Notice kind="error" onDismiss={() => setError(null)}>
          {error}
        </Notice>
      )}
      {saved && (
        <Notice kind="success" onDismiss={() => setSaved(null)}>
          Saved to {saved}. Whoever opens it needs the same version of this game.
        </Notice>
      )}
      <div className="row wrap">
        <p className="grow">{list.length === 0 ? "Finish a match and it shows up here." : "Your last 20 matches, and every match you keep."}</p>
        <button type="button" onClick={() => void openFile()}>
          Open a shared replay…
        </button>
      </div>
      <ul className="replay-list" aria-label="Replays">
        {list.map((r) => (
          <li key={r.file} className="panel" aria-label={titleOf(r)}>
            <div className="grow stack tight">
              <strong>{titleOf(r)}</strong>
              <span className="small">
                {r.winners.length ? `${r.winners.map((p) => nameOf(r, p)).join(" and ")} won` : "No winner"} on turn {r.turns} · {formatDate(r.playedAt)} · version {r.gameVersion}
              </span>
            </div>
            <button type="button" className="primary" onClick={() => setWatching({ source: { type: "kept", file: r.file }, title: titleOf(r) })}>
              Watch
            </button>
            <button type="button" aria-pressed={r.favorite} title={r.favorite ? "Kept until you delete it" : "Keep it when newer matches push out the old ones"} onClick={() => void run(async () => (await playerApi.favoriteReplay(r.file, !r.favorite), await load()))}>
              {r.favorite ? "★ Kept" : "☆ Keep"}
            </button>
            <button type="button" title="Saves a file. It shows both players' hands." onClick={() => void share(r)}>
              Share, with both hands…
            </button>
            <button type="button" className="danger" onClick={() => setDeleting(r)}>
              Delete
            </button>
          </li>
        ))}
      </ul>
      {deleting && (
        <ConfirmDialog
          title="Delete replay"
          message={<>Delete the replay of “{titleOf(deleting)}”? This cannot be undone.</>}
          confirmLabel="Delete replay"
          danger
          onConfirm={() => {
            const r = deleting;
            setDeleting(null);
            void run(async () => (await playerApi.deleteReplay(r.file), await load()));
          }}
          onCancel={() => setDeleting(null)}
        />
      )}
      {watching && <ReplayTheater source={watching.source} projectId={gameId} title={watching.title} onClose={() => setWatching(null)} />}
    </div>
  );
}
