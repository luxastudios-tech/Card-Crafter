// An online match at the usual table.
import { useEffect, useMemo, useState } from "react";
import { ConfirmDialog, Notice } from "../components/ui";
import { PlayTable } from "../routes/GameTable";
import { errorMessage } from "../api/client";
import { asBench, onlineApi, onlineConnection, waitText, type OnlineState, type OnlineTable } from "./model";

/** Milliseconds since the program last told about the table; counts on by itself. */
function useSince(t: OnlineTable, counts: boolean): number {
  const at = useMemo(() => performance.now(), [t]);
  const [, again] = useState(0);
  useEffect(() => {
    if (!counts) return;
    const timer = setInterval(() => again((n) => n + 1), 500);
    return () => clearInterval(timer);
  }, [counts]);
  return performance.now() - at;
}

const clock = (ms: number) => {
  const s = Math.max(0, Math.ceil(ms / 1000));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
};

/** How long each player may still think. */
function Clocks({ t, nameOf }: { t: OnlineTable; nameOf: (p: number) => string }) {
  const since = useSince(t, t.timeRuns.length > 0);
  return (
    <div className="online-clocks" role="group" aria-label="Time left">
      {t.timeLeft.map((left, p) => {
        const runs = t.timeRuns.includes(p);
        const now = runs ? left - since : left;
        return (
          <span key={p} className={`${runs ? "runs" : ""} ${runs && now < 10_000 ? "short" : ""}`}>
            {p === t.seat ? "You" : nameOf(p)} <b>{clock(now)}</b>
          </span>
        );
      })}
    </div>
  );
}

/** The other player is gone; after the agreed wait the win can be claimed. */
function Away({ t, name }: { t: OnlineTable; name: string }) {
  const left = (t.claimIn ?? 0) - useSince(t, (t.claimIn ?? 0) > 0);
  const [error, setError] = useState<string | null>(null);
  return (
    <Notice kind="warning">
      {name} lost the connection. The match waits for them to come back.{" "}
      {left > 0 ? (
        <>If they don't, you can claim the win in {clock(left)}.</>
      ) : (
        <button type="button" onClick={() => void onlineApi.claim().catch((e) => setError(errorMessage(e)))}>
          Claim the win
        </button>
      )}
      {error && ` ${error}`}
    </Notice>
  );
}

export function OnlineMatch({ projectId, online, onLeave }: { projectId: string; online: OnlineState; onLeave: () => void }) {
  const t = online.table!;
  const hosting = online.code !== null;
  const [leaving, setLeaving] = useState(false);
  const live = useMemo(() => asBench(t), [t.change]);
  const nameOf = (p: number) => t.players[p] || `Player ${p + 1}`;
  const over = t.phase === "finished" || t.phase === "closed" || t.view!.status.type === "finished";
  const status = t.view!.status;
  const lost = status.type === "finished" && !status.winners.includes(t.seat);
  const note = (
    <div className="online-note">
      {!over && t.timeLeft.length > 0 && <Clocks t={t} nameOf={nameOf} />}
      {t.reconnecting && !over && <Notice kind="warning">The connection to {nameOf(0)} is lost. Trying to reach them again…</Notice>}
      {!over && !t.reconnecting && t.away.map((p) => <Away key={p} t={t} name={nameOf(p)} />)}
      {t.phase === "closed" && t.closed && <Notice kind="warning">The match stopped: {t.closed.message}. To go on later, open Play online in this game.</Notice>}
      {t.phase === "finished" && t.endedBy === "away" && <Notice>{lost ? `You were gone for longer than ${waitText(t.terms)}, and ${nameOf(1 - t.seat)} claimed the win.` : `${nameOf(1 - t.seat)} did not come back in time.`}</Notice>}
      {t.phase === "finished" && t.endedBy === "time" && <Notice>{lost ? "Your time ran out." : `${nameOf(1 - t.seat)}'s time ran out.`}</Notice>}
      {t.phase === "finished" && t.fair === true && <Notice kind="success">Your computer played the match again and it checks out: the shuffles and every move were fair.</Notice>}
      {t.phase === "finished" && t.fair === false && <Notice kind="error">This match did not check out: {t.unfairBecause}.</Notice>}
    </div>
  );
  return (
    <>
      <PlayTable projectId={projectId} player header={<span />} online={{ seat: t.seat, conn: onlineConnection, live, note, faces: t.faces }} onLeave={() => (over ? onLeave() : setLeaving(true))} />
      {leaving && (
        <ConfirmDialog
          title="Leave the match"
          message={
            hosting
              ? `The match is saved. It runs on your computer, so it goes on when you open Play online in this game again and ${nameOf(1 - t.seat)} comes back. To end it for good, concede first.`
              : `The match is saved, and you can come back with Play online in this game. After ${waitText(t.terms)} ${nameOf(0)} may claim the win. To end it for good, concede first.`
          }
          confirmLabel="Leave"
          danger
          onCancel={() => setLeaving(false)}
          onConfirm={onLeave}
        />
      )}
    </>
  );
}
