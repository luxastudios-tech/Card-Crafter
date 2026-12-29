// The studio's Test tab for a run: play it from any fight. The run is kept on
// this computer only, and prizes are only shown.
import { useCallback, useEffect, useState } from "react";
import { api } from "../api/client";
import type { Deck, SetupSnapshot } from "../api/types";
import type { FrontHost } from "../frontend/ScreenRenderer";
import { PlayTable } from "../routes/GameTable";
import { NumberInput } from "../setup/controls";
import { RunPlay } from "./RunPlay";
import type { Current, Run, TestedRun } from "./types";

export function RunTest({ projectId, run, snap, decks, host }: { projectId: string; run: Run; snap: SetupSnapshot; decks: Deck[]; host: FrontHost }) {
  const key = `run-test:${projectId}:${run.id}`;
  const [view, setView] = useState<TestedRun | null>(null);
  const [from, setFrom] = useState(1);
  const [playing, setPlaying] = useState(false);
  const keep = useCallback(
    (t: TestedRun) => {
      setView(t);
      if (t.run) localStorage.setItem(key, JSON.stringify(t.run));
      else localStorage.removeItem(key);
    },
    [key],
  );
  useEffect(() => {
    let was: Current | null = null;
    try {
      was = JSON.parse(localStorage.getItem(key) ?? "null") as Current | null;
    } catch {
      // Nothing to go on with.
    }
    const none = () => setView({ run: null, current: null, ended: null, got: [] });
    if (!was) none();
    // A run from an older version of this one: begin again.
    else api.testRun(run.id, was, null).then(keep).catch(none);
  }, [key, keep, run.id]);

  if (!view) return <p className="muted">Loading…</p>;
  if (playing)
    return (
      <div className="stack">
        <div className="way-back">
          <button type="button" className="small" onClick={() => setPlaying(false)}>
            ← {run.name}
          </button>
        </div>
        <PlayTable
          projectId={projectId}
          player
          header={<span />}
          staged
          onLeave={() => setPlaying(false)}
          afterMatch={async () => {
            const wins = view.run!.wins;
            const t = await api.testRunFought(run.id, view.run!);
            keep(t);
            if (t.ended) return t.ended.wins >= t.ended.fights ? "The last fight is won. The run is finished." : "The fight is lost, and the run is over.";
            return t.current!.wins > wins ? "The fight is won. Go back to choose what to take." : "A draw: the fight is played again.";
          }}
        />
      </div>
    );
  return (
    <>
      <div className="row wrap">
        {!view.current && <NumberInput label="Start at fight" value={from} min={1} max={run.fights} onChange={(v) => setFrom(Math.max(1, Math.min(run.fights, Math.round(v ?? 1))))} />}
        <p className="small muted">Nothing you do here changes the project.</p>
      </div>
      <RunPlay
        run={run}
        current={view.current}
        ended={view.ended}
        got={view.got}
        snap={snap}
        host={host}
        decks={decks.map((d) => ({ id: d.id, name: d.name, description: d.description, cards: d.cards }))}
        onStep={async (s) => keep(await api.testRun(run.id, view.run, s, s.type === "start" ? from - 1 : 0))}
        tools={
          view.current && !view.current.offer ? (
            <button type="button" className="small" title="Go on without playing this fight" onClick={() => void api.testRunWin(run.id, view.run!).then(keep)}>
              Count as won
            </button>
          ) : undefined
        }
        onFight={async () => {
          const f = await api.testRunFight(run.id, view.run!);
          localStorage.setItem(key, JSON.stringify(f.run));
          setView({ ...view, run: f.run, current: { ...view.current!, fighting: true } });
          setPlaying(true);
        }}
      />
    </>
  );
}
