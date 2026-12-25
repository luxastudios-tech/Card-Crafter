// An online match at the usual table.
import { useMemo, useState } from "react";
import { ConfirmDialog, Notice } from "../components/ui";
import { PlayTable } from "../routes/GameTable";
import { asBench, onlineConnection, type OnlineState } from "./model";

export function OnlineMatch({ projectId, online, onLeave }: { projectId: string; online: OnlineState; onLeave: () => void }) {
  const t = online.table!;
  const hosting = online.code !== null;
  const [leaving, setLeaving] = useState(false);
  const live = useMemo(() => asBench(t), [t.change]);
  const nameOf = (p: number) => t.players[p] || `Player ${p + 1}`;
  const over = t.phase === "finished" || t.phase === "closed" || t.view!.status.type === "finished";
  const note = (
    <>
      {t.reconnecting && !over && <Notice kind="warning">The connection to {nameOf(0)} is lost. Trying to reach them again…</Notice>}
      {!over && t.away.map((p) => <Notice key={p} kind="warning">{nameOf(p)} lost the connection. The match waits for them to come back.</Notice>)}
      {t.phase === "closed" && t.closed && <Notice kind="warning">The match ended early: {t.closed.message}.</Notice>}
      {t.phase === "finished" && t.fair === true && <Notice kind="success">Your computer played the match again and it checks out: the shuffles and every move were fair.</Notice>}
      {t.phase === "finished" && t.fair === false && <Notice kind="error">This match did not check out: {t.unfairBecause}.</Notice>}
    </>
  );
  return (
    <>
      <PlayTable projectId={projectId} player header={<span />} online={{ seat: t.seat, conn: onlineConnection, live, note }} onLeave={() => (over ? onLeave() : setLeaving(true))} />
      {leaving && (
        <ConfirmDialog
          title="Leave the match"
          message={hosting ? "The match runs on your computer, so it ends for both of you when you leave. Concede first if you want it to count as finished." : "You can't come back to the match once you leave it. Concede first if you want it to count as finished."}
          confirmLabel="Leave"
          danger
          onCancel={() => setLeaving(false)}
          onConfirm={onLeave}
        />
      )}
    </>
  );
}
