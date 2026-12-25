// Events, login gifts and reward tracks as players see them. Homebrew Player
// shows them, and the studio previews them with a sample player.
import type { ReactNode } from "react";
import type { Card, FrontAction, SetupSnapshot } from "../api/types";
import { FrontButton } from "../frontend/ScreenRenderer";
import { GoalRow, timeUntil } from "../progression/GoalsView";
import type { ProgressView } from "../progression/goalTypes";
import { Prize } from "../campaigns/StopScreen";
import { clock, timeLeft, whenText } from "../shop/dates";
import { BannerView } from "./Banner";
import { DAY_WORDS, GiftsScreen, dayState } from "./GiftsScreen";
import { ownGifts } from "./giftsDesign";
import type { LiveView, Track } from "./types";

export interface LiveProps {
  snap: SetupSnapshot;
  cards: Map<string, Card>;
  progress: ProgressView;
}
const NOTHING: LiveView = { events: [], tracks: [] };

/** `run`: opens the event's shops and campaigns; missing where nothing can. */
export function EventsView({ snap, cards, progress, run, onTracks }: LiveProps & { run?: (a: FrontAction) => void; /** Shows the reward tracks. */ onTracks?: () => void }) {
  const live = progress.live ?? NOTHING;
  const rules = snap.rules;
  const shown = live.events.flatMap((v) => (rules.live?.events ?? []).filter((e) => e.id === v.id).map((e) => ({ e, v })));
  if (!shown.length) return <p className="muted">No event is on right now. Come back soon.</p>;
  return (
    <div className="stack live-events" aria-label="Events">
      {shown.map(({ e, v }) => {
        const banner = { ...e.banner, title: e.banner.title || e.name };
        const shops = (rules.campaigns?.shops ?? []).filter((s) => !s.campaign && (e.shops?.includes(s.id) || e.items?.some((i) => i.startsWith(`${s.id}/`))));
        const campaigns = (rules.campaigns?.list ?? []).filter((c) => e.campaigns?.includes(c.id));
        const quests = v.quests.flatMap((s) => (e.quests ?? []).filter((g) => g.id === s.id).map((g) => ({ g, s })));
        const money = progress.money.filter((m) => e.currencies?.includes(m.id));
        return (
          <section key={e.id} className={`stack live-event${v.on ? "" : " soon"}`} aria-label={e.name}>
            <BannerView banner={banner} until={v.on ? v.dates.until : undefined} />
            {!v.on && <strong>{whenText(v.dates)}</strong>}
            {e.description && <p className="live-text">{e.description}</p>}
            {v.on && (
              <>
                {money.length > 0 && <p className="live-money">{money.map((m) => `You have ${m.icon ? `${m.icon} ` : ""}${m.amount} ${m.name}`).join(" · ")}</p>}
                {(run || onTracks) && (shops.length > 0 || campaigns.length > 0 || (e.tracks?.length ?? 0) > 0) && (
                  <div className="row wrap">
                    {run && shops.map((s) => <FrontButton key={s.id} label={s.name} onClick={() => run({ type: "shop", shop: s.id })} />)}
                    {run && campaigns.map((c) => <FrontButton key={c.id} label={c.name} onClick={() => run({ type: "campaign", campaign: c.id })} />)}
                    {onTracks && !!e.tracks?.length && <FrontButton label="Prizes" onClick={onTracks} />}
                  </div>
                )}
                {quests.length > 0 && (
                  <ul className="goal-list" aria-label={`Quests of ${e.name}`}>
                    {quests.map(({ g, s }) => (
                      <GoalRow key={g.id} goal={g} state={s} snap={snap} cards={cards} />
                    ))}
                  </ul>
                )}
              </>
            )}
          </section>
        );
      })}
    </div>
  );
}

export function GiftsView({ snap, cards, progress, onTake, busy, untitled, gameName = "", run, onBack }: LiveProps & { onTake?: () => void; busy?: boolean; /** For a page the creator designed. */ gameName?: string; run?: (a: FrontAction) => void; onBack?: () => void; /** The heading is somewhere else. */ untitled?: boolean }) {
  const rules = snap.rules.live?.login;
  const me = progress.live?.login;
  const days = rules?.days ?? [];
  if (!me || !days.length) return <p className="muted">This game has no daily gifts.</p>;
  if (ownGifts(snap.rules)) return <GiftsScreen snap={snap} cards={cards} state={me} busy={busy} onTake={onTake} gameName={gameName} run={run} onBack={onBack} />;
  const midnight = clock();
  midnight.setHours(24, 0, 0, 0);
  const all = me.taken >= days.length && !me.ready;
  return (
    <div className="stack live-gifts" aria-label="Daily gifts">
      {!untitled && <h3>{rules?.name || "Daily gifts"}</h3>}
      <ol className="gift-days" aria-label={rules?.name || "Daily gifts"}>
        {days.map((d, i) => {
          const state = dayState(i, me);
          return (
            <li key={i} className={`gift-day ${state}`} aria-label={`Day ${i + 1}: ${DAY_WORDS[state]}`}>
              <strong>Day {i + 1}</strong>
              <span className="gift-prizes">{d.rewards?.length ? d.rewards.map((r, k) => <Prize key={k} reward={r} snap={snap} cards={cards} />) : <small>Nothing today</small>}</span>
              {state === "taken" && (
                <span className="gift-mark" aria-hidden>
                  ✓
                </span>
              )}
            </li>
          );
        })}
      </ol>
      {onTake &&
        (me.ready ? (
          <FrontButton label="Take today's gift" disabled={busy} onClick={onTake} />
        ) : (
          <p>{all && !rules?.again ? "You have every gift." : `Your next gift comes in ${timeUntil(midnight, clock())}.`}</p>
        ))}
      {rules?.inARow && <p className="small">Come back every day: missing one starts again from the first gift.</p>}
    </div>
  );
}

const how = (t: Track) =>
  [t.perWin && `${t.perWin} for a win`, t.perLoss && `${t.perLoss} for a loss`, t.perMatch && `${t.perMatch} for every match`, t.perQuest && `${t.perQuest} for every quest`].filter(Boolean).join(", ");

export function TracksView({ snap, cards, progress }: LiveProps): ReactNode {
  const shown = (progress.live ?? NOTHING).tracks.flatMap((v) => (snap.rules.live?.tracks ?? []).filter((t) => t.id === v.id).map((t) => ({ t, v })));
  if (!shown.length) return <p className="muted">No reward track is on right now.</p>;
  return (
    <div className="stack live-tracks" aria-label="Reward tracks">
      {shown.map(({ t, v }) => {
        const steps = [...(t.steps ?? [])].sort((a, b) => a.points - b.points);
        const next = steps.find((s) => s.points > v.points);
        const from = [...steps].reverse().find((s) => s.points <= v.points)?.points ?? 0;
        return (
          <section key={t.id} className="stack live-track" aria-label={t.name}>
            <div className="row wrap">
              <h3>{t.name}</h3>
              <span className="spacer" />
              {v.dates.until && <span className="small">{timeLeft(v.dates)}</span>}
            </div>
            {t.description && <p className="live-text">{t.description}</p>}
            <div className="row track-now">
              <strong>{v.points} points</strong>
              <progress value={next ? v.points - from : 1} max={next ? next.points - from : 1} aria-label={`Way to the next prize of ${t.name}`} />
              <span>{next ? `${next.points - v.points} to go` : "All prizes reached"}</span>
            </div>
            <ol className="track-steps" aria-label={`Prizes of ${t.name}`}>
              {steps.map((s) => {
                const got = v.given.includes(s.id);
                return (
                  <li key={s.id} className={`track-step${got ? " got" : s === next ? " next" : ""}`} aria-label={`${s.points} points${got ? ": yours" : ""}`}>
                    <span className="track-dot">{got ? "✓" : s.points}</span>
                    {s.rewards?.length ? s.rewards.map((r, i) => <Prize key={i} reward={r} snap={snap} cards={cards} />) : <small>No prize</small>}
                  </li>
                );
              })}
            </ol>
            {how(t) && <p className="small">Points: {how(t)}.</p>}
          </section>
        );
      })}
    </div>
  );
}

