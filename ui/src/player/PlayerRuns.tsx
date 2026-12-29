// Homebrew Player's Runs section: pick a run, or go on with the one being
// played. The core keeps it and decides everything.
import { useCallback, useEffect, useMemo, useState } from "react";
import { api, assetUrl, errorMessage } from "../api/client";
import type { Card, FrontAction, SetupSnapshot } from "../api/types";
import { Notice } from "../components/ui";
import { FrontRoot, ScreenView, type FrontHost } from "../frontend/ScreenRenderer";
import { HubPage, HubWait, Shelf, useHubMaybe } from "../hub/HubPage";
import { newsMayHaveCome } from "../progression/NewsToasts";
import { PlayTable } from "../routes/GameTable";
import { bestText } from "../runs/model";
import { RunPlay } from "../runs/RunPlay";
import type { Run, RunsView } from "../runs/types";
import { playerApi } from "./api";
import { useNewMatch } from "./useNewMatch";

export function PlayerRuns({ gameId, gameName, playerName = "", only, run: press, afterMatch, onChange }: { gameId: string; gameName: string; playerName?: string; /** A button that opens one run. */ only?: string; /** Buttons creators placed on a run's screen. */ run?: (a: FrontAction) => void; afterMatch: () => Promise<string | null>; onChange?: () => void }) {
  const [data, setData] = useState<{ snap: SetupSnapshot; cards: Card[] } | null>(null);
  const [view, setView] = useState<RunsView | null>(null);
  const [open, setOpen] = useState<string | null>(null);
  const [playing, setPlaying] = useState(false);
  const { begin, question } = useNewMatch();
  const [error, setError] = useState<string | null>(null);
  /** Results shown already: a new one after a match is told. */
  const [seen, setSeen] = useState<number | null>(null);
  const load = useCallback(async () => {
    try {
      const [snap, cards, now] = await Promise.all([api.getSetup(), api.listCards({}), playerApi.runs()]);
      setData({ snap, cards });
      setView(now);
      setSeen((s) => s ?? now.results.length);
      newsMayHaveCome();
    } catch (e) {
      setError(errorMessage(e));
    }
  }, []);
  useEffect(() => {
    if (!playing) void load();
  }, [load, playing]);
  const host = useMemo<FrontHost | null>(() => data && { gameName, snap: data.snap, cards: new Map(data.cards.map((c) => [c.id, c])), profile: { name: playerName }, ownership: null, run: press ?? (() => {}) }, [data, gameName, playerName, press]);

  const hub = useHubMaybe();
  if ((!data || !view || !host) && hub) return <HubWait title="Runs" error={error} />;
  if (!data || !view || !host) return error ? <Notice kind="error">{error}</Notice> : <p className="muted">Loading…</p>;
  const list = data.snap.rules.campaigns?.runs ?? [];
  const going = view.current?.run;
  const alone = only ?? (list.length === 1 ? list[0].id : undefined);
  const id = open ?? going ?? alone;
  const run = list.find((r) => r.id === id);
  if (playing)
    return (
      <div className="stack">
        <div className="way-back">
          <button type="button" className="small" onClick={() => setPlaying(false)}>
            ← {run?.name ?? "Run"}
          </button>
        </div>
        <PlayTable projectId={gameId} player header={<span />} afterMatch={afterMatch} defaultName={playerName} onLeave={() => setPlaying(false)} staged />
      </div>
    );
  const front = data.snap.rules.frontEnd ?? {};
  const cover = (r: Run) =>
    r.imageAssetId ? (
      <img src={assetUrl(r.imageAssetId)} alt="" />
    ) : (
      <FrontRoot front={front} className="camp-root">
        <ScreenView screen={{ ...(r.screen ?? { id: "run" }), name: r.name }} front={front} host={{ ...host, designing: true }} />
      </FrontRoot>
    );
  if (!run && hub)
    return (
      <HubPage title="Runs">
        <Shelf label="Runs" onOpen={setOpen} list={list.map((r) => ({ id: r.id, name: r.name, text: r.description, verb: "Set out", line: bestText(r, view.best[r.id]), part: (view.best[r.id] ?? 0) / Math.max(1, r.fights), cover: cover(r) }))} />
      </HubPage>
    );
  if (!run)
    return (
      <ul className="camp-list" aria-label="Runs">
        {list.map((r) => (
          <li key={r.id} aria-label={r.name}>
            <div className="camp-cover" aria-hidden inert>
              {cover(r)}
            </div>
            <h3>{r.name}</h3>
            {r.description && <p>{r.description}</p>}
            <div className="row">
              <button type="button" className="primary" aria-label={`Open ${r.name}`} onClick={() => setOpen(r.id)}>
                Set out
              </button>
              <span className="small">{bestText(r, view.best[r.id])}</span>
            </div>
          </li>
        ))}
      </ul>
    );
  const last = view.results[0];
  const isNew = !view.current && !!last && last.run === run.id && seen !== null && view.results.length > seen;
  return (
    <>
      <RunPlay
        key={run.id}
        run={run}
        current={going === run.id ? view.current : null}
        ended={isNew ? last : null}
        // A run that ended at the table paid when the match was counted.
        got={view.ended ? view.got : isNew ? (run.prizes ?? []).filter((p) => p.wins <= last.wins).flatMap((p) => p.rewards) : []}
        best={view.best[run.id]}
        snap={data.snap}
        host={host}
        decks={view.starters}
        onLeave={alone || going ? undefined : () => {
          setSeen(view.results.length);
          setOpen(null);
        }}
        onStep={async (s) => {
          setOpen(run.id);
          if (s.type === "start") setSeen(view.results.length);
          setView(await playerApi.runStep(run.id, s));
          onChange?.();
          newsMayHaveCome();
        }}
        onFight={async () => {
          setOpen(run.id);
          if (!(await begin(() => playerApi.startRunMatch(playerName)))) return;
          setPlaying(true);
        }}
      />
      {question}
    </>
  );
}
