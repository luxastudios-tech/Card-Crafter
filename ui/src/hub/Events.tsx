// Events: everything that is going on, one thing at a time, each with its
// quests, prizes and shop: events, runs, tournaments, gifts and the track.
import { useState, type ReactNode } from "react";
import { assetUrl } from "../api/client";
import type { LiveEvent, Track } from "../live/types";
import { goalText } from "../progression/goals";
import type { Goal, GoalView } from "../progression/goalTypes";
import { newsMayHaveCome } from "../progression/NewsToasts";
import type { TournamentRules } from "../progression/tournamentTypes";
import type { Run } from "../runs/types";
import { timeLeft, whenText } from "../shop/dates";
import { GiftsScreen } from "../live/GiftsScreen";
import { ownGifts } from "../live/giftsDesign";
import { hasBonusCodes, hasCodes, hasGifts, hasUnlockPacks, hasUnlocks } from "../live/model";
import { waitingPacks } from "../live/unlocks";
import { UnlocksView } from "../live/UnlocksView";
import { ArtBox, Bar, Coin, Cta, cx, Go, GoodTile, num, Panel, Pills, RewardArt, rewardsText, sceneFor } from "./bits";
import { useHub } from "./context";
import { rewardArt } from "./goods";
import { giftTaken, useOngoing, wins } from "./Home";
import { SCENES } from "./scenes";
import { onTrack } from "./ways";

type Entry = { id: string; name: string; line: string; picture: string; news?: boolean; /** Drawn by the creator, to the edges. */ own?: boolean; body: () => ReactNode };

export function Events({ at }: { at?: string }) {
  const h = useHub();
  const r = h.snap.rules;
  const { data } = h;
  const live = data.progress?.live;
  const list: Entry[] = useOngoing().flatMap((o): Entry[] => {
    const e = r.live?.events?.find((x) => x.id === o.id);
    if (e) return [{ ...o, body: () => <EventBody key={e.id} event={e} /> }];
    const run = r.campaigns?.runs?.find((x) => x.id === o.id);
    if (run) return [{ ...o, body: () => <RunBody key={run.id} run={run} /> }];
    const cup = r.progression?.tournaments?.find((x) => x.id === o.id);
    return cup ? [{ ...o, body: () => <CupBody key={cup.id} cup={cup} /> }] : [];
  });
  for (const v of live?.tracks ?? []) {
    const t = r.live?.tracks?.find((x) => x.id === v.id);
    if (!t) continue;
    const now = onTrack(t, v.points);
    list.push({ id: `track:${t.id}`, name: t.name, line: now.next ? `${num(now.next.points - v.points)} points to the next prize` : "Every prize is yours", picture: SCENES.find((s) => s.id === "peak")!.url, body: () => <TrackBody key={t.id} track={t} points={v.points} given={v.given} until={timeLeft(v.dates)} /> });
  }
  if (live?.login && hasGifts(r)) list.push({ id: "gifts", name: r.live?.login?.name || "Daily gifts", line: live.login.ready ? "Today's gift is ready" : live.login.taken >= (r.live?.login?.days?.length ?? 0) && !r.live?.login?.again ? "All taken" : "Back tomorrow", picture: SCENES.find((s) => s.id === "morning")!.url, news: live.login.ready, own: !!ownGifts(r), body: () => <GiftsBody key="gifts" /> });
  if (hasUnlocks(r)) {
    const n = waitingPacks(r, data.progress).reduce((a, x) => a + x.count, 0);
    list.push({ id: "unlocks", name: hasUnlockPacks(r) ? (hasCodes(r) ? "Codes and Unlock Packs" : "Unlock Packs") : hasBonusCodes(r) ? "Bonus codes" : "Codes", line: n ? `${n} to open` : hasCodes(r) ? "Enter a code" : "None to open", picture: SCENES.find((s) => s.id === "gloom")?.url ?? sceneFor("unlocks"), news: n > 0, body: () => <UnlocksBody key="unlocks" /> });
  }

  const wanted = at === "tracks" ? "track:" : at === "runs" ? (r.campaigns?.runs?.[0]?.id ?? "") : at === "tournaments" ? (r.progression?.tournaments?.[0]?.id ?? "") : at;
  const [id, setId] = useState(() => list.find((x) => wanted && (x.id === wanted || (wanted === "track:" && x.id.startsWith(wanted))))?.id ?? list[0]?.id);
  const cur = list.find((x) => x.id === id) ?? list[0];
  return (
    <>
      <h1 className="hub-title">Events</h1>
      {cur ? (
        <div className="hub-split">
          <div className={cx("hub-side events", list.length > 5 && "hub-scroll many")} role="group" aria-label="Ongoing events">
            {list.map((x) => (
              <button key={x.id} type="button" className="hub-mode" aria-pressed={x.id === cur.id} onClick={() => setId(x.id)}>
                <i className="art" style={{ backgroundImage: `url("${x.picture}")` }} />
                <span className="cap">
                  <b>{x.name}</b>
                  <em>{x.line}</em>
                </span>
                {x.news && <u />}
              </button>
            ))}
          </div>
          <Panel label={cur.name} className={cx("event-panel", cur.own && "own")}>
            {cur.body()}
          </Panel>
        </div>
      ) : (
        <p className="hub-text hub-nothing">No event is on right now. Come back soon.</p>
      )}
    </>
  );
}

function Top({ name, text, picture, children }: { name: string; text?: string; picture?: string; children?: ReactNode }) {
  return (
    <div className="event-top">
      <i style={{ backgroundImage: `url("${picture}")` }} />
      <div>
        <h2 className={name.length > 20 ? "long" : undefined}>{name}</h2>
        {text && <p className="hub-text">{text}</p>}
        {children}
      </div>
    </div>
  );
}

/** Quests pay by themselves the moment they are done. */
function Quests({ goals, states }: { goals: Goal[]; states: GoalView[] }) {
  const h = useHub();
  return (
    <ul className="event-quests">
      {states.flatMap((s) => goals.filter((g) => g.id === s.id).map((g) => (
        <li key={g.id} className={s.done ? "done" : undefined}>
          {g.rewards?.[0] ? <ArtBox art={rewardArt(g.rewards[0], h.snap)} w={62} h={66} /> : <span style={{ width: 62 }} />}
          <span className="what">
            <b>{g.name}</b>
            <em>{g.description || goalText(g, h.snap, (id) => h.cards.get(id)?.name)}</em>
          </span>
          <span className="far">
            <Bar part={s.done ? 1 : s.n / Math.max(1, s.target)} label={g.name} />
            <em>{s.done ? "Done" : `${num(s.n)} / ${num(s.target)}`}</em>
          </span>
          <span className="pay">{s.done ? "Paid" : rewardsText(h, g.rewards)}</span>
        </li>
      )))}
    </ul>
  );
}

function EventBody({ event: e }: { event: LiveEvent }) {
  const h = useHub();
  const r = h.snap.rules;
  const v = h.data.progress?.live?.events.find((x) => x.id === e.id);
  const goods = h.goods.filter((g) => g.event === e.id);
  const [part, setPart] = useState<"main" | "shop">("main");
  const money = (r.progression?.currencies ?? []).filter((c) => e.currencies?.includes(c.id));
  const campaigns = (r.campaigns?.list ?? []).filter((c) => e.campaigns?.includes(c.id));
  const left = v?.on ? timeLeft(v.dates) : whenText(v?.dates);
  const pays = money.filter((c) => c.currency.perMatch || c.currency.perWin || c.currency.perLoss).map((c) => {
    const x = c.currency;
    return [x.perMatch && `${x.perMatch} ${x.name} for every match`, x.perWin && `${x.perWin} ${x.perMatch ? "more" : x.name} for a win`, x.perLoss && `${x.perLoss} ${x.perMatch || x.perWin ? "" : x.name} for a loss`.replace("  ", " ")].filter(Boolean).join(", ");
  });
  const mine = h.data.progress?.money.filter((m) => e.currencies?.includes(m.id)) ?? [];
  return (
    <>
      <Top name={e.banner.title || e.name} text={e.banner.text || e.description} picture={e.banner.imageAssetId ? assetUrl(e.banner.imageAssetId) : sceneFor(e.id)}>
        {goods.length > 0 && (
          <Pills
            label="Event or its shop"
            value={part}
            onPick={setPart}
            list={[
              { id: "main", name: "Quests" },
              { id: "shop", name: <>{money[0] && <Coin id={money[0].id} size={34} />} Event shop</> },
            ]}
          />
        )}
      </Top>
      {part === "shop" ? (
        <div className="hub-scroll event-shop">
          <div className="shop-grid four">
            {goods.map((g) => (
              <GoodTile key={g.id} good={g} art={{ w: 200, h: 250, top: 20 }} style={{ height: 430 }} />
            ))}
          </div>
        </div>
      ) : (
        <div className="hub-scroll event-main">
          {v?.quests.length ? <Quests goals={e.quests ?? []} states={v.quests} /> : <p className="hub-text">{v?.on ? "Play matches while it lasts." : "It has not started yet."}</p>}
        </div>
      )}
      <div className="event-foot">
        <p className="hub-text">
          {mine.map((m) => `You have ${num(m.amount)} ${m.name}. `)}
          {pays.length > 0 && `Matches pay ${pays.join("; ")}. `}
          {left && `${left}.`}
        </p>
        {campaigns.map((c) => (
          <Cta key={c.id} onClick={() => h.run({ type: "campaign", campaign: c.id })}>
            {c.name}
          </Cta>
        ))}
        {v?.on && (
          <Cta hot onClick={() => h.go("play")} style={{ minWidth: 176 }}>
            Play
          </Cta>
        )}
      </div>
    </>
  );
}

function RunBody({ run }: { run: Run }) {
  const h = useHub();
  const now = h.data.runs?.current?.run === run.id ? h.data.runs.current : null;
  const other = h.data.runs?.current && !now;
  const best = Math.max(now?.wins ?? 0, h.data.runs?.best[run.id] ?? 0);
  const prizes = [...(run.prizes ?? [])].sort((a, b) => a.wins - b.wins);
  const all = Math.min(run.fights, 10);
  const marks = run.fights <= 10 ? Array.from({ length: all }, (_, i) => i + 1) : prizes.map((p) => p.wins);
  return (
    <>
      <Top name={run.name} text={run.description} picture={run.imageAssetId ? assetUrl(run.imageAssetId) : sceneFor(run.id)} />
      <div className="event-main run">
        <h3 className="hub-sec">Prizes</h3>
        <ol className="event-wins">
          {marks.map((n) => {
            const p = prizes.find((x) => x.wins === n);
            return (
              <li key={n} className={n <= best ? "hit" : undefined}>
                <i>{n}</i>
                <span>{p ? rewardsText(h, p.rewards) : ""}</span>
              </li>
            );
          })}
        </ol>
      </div>
      <div className="event-foot">
        <div>
          <b>{now ? `Your run: ${wins(now.wins)} so far` : best ? `Best run: ${wins(best)}` : `Win ${run.fights} fights`}</b>
          <p className="hub-text">{other ? "You are in another run. Finish or give it up first." : "One loss ends the run. The prizes for your wins are yours to keep."}</p>
        </div>
        <Go small onClick={() => h.run({ type: "run", run: run.id })} style={{ width: 360, height: 100 }}>
          {now ? "Continue" : "Enter"}
        </Go>
      </div>
    </>
  );
}

function CupBody({ cup }: { cup: TournamentRules }) {
  const h = useHub();
  const now = h.data.tournaments?.current?.id === cup.id ? h.data.tournaments.current : null;
  const last = h.data.tournaments?.history.find((x) => x.id === cup.id);
  const first = cup.prizes?.find((p) => p.place === 1) ?? cup.prizes?.[0];
  const name = (i: number | null) => (i === null ? "Nobody" : i === 0 ? "You" : (now?.players[i] ?? "Rival"));
  const rounds = cup.format === "bracket" ? Math.max(1, Math.ceil(Math.log2(cup.players))) : 0;
  return (
    <>
      <Top name={cup.name} text={cup.description} picture={cup.imageAssetId ? assetUrl(cup.imageAssetId) : sceneFor(cup.id)} />
      <div className="event-main hub-scroll">
        {now && now.rounds.length > 0 && now.format === "bracket" ? (
          <div className="event-bracket">
            {Array.from({ length: now.roundCount }, (_, k) => (
              <div key={k}>
                <h3 className="hub-sec">{k === now.roundCount - 1 ? "Final" : `Round ${k + 1}`}</h3>
                {(now.rounds[k] ?? Array.from({ length: Math.max(1, cup.players >> (k + 1)) }, () => null)).map((g, i) => (
                  <div key={i} className="pair">
                    {[0, 1].map((s) => (
                      <span key={s} className={cx("seat", g?.sides[s] === 0 && "me", g?.winner !== undefined && g.winner !== g.sides[s] && "out")}>
                        {g ? name(g.sides[s as 0 | 1]) : "?"}
                      </span>
                    ))}
                  </div>
                ))}
              </div>
            ))}
          </div>
        ) : (
          <ul className="event-facts">
            <li>
              <b>{cup.players}</b> players, you among them
            </li>
            <li>
              <b>{rounds || cup.players - 1}</b> {rounds ? "rounds; a loss sends a player home" : "matches; everyone meets everyone"}
            </li>
            <li>
              <b>{cup.bestOf}</b> {cup.bestOf === 1 ? "game decides a match" : "games a match at most"}
            </li>
          </ul>
        )}
      </div>
      <div className="event-foot">
        <div>
          {first && <b>First place: {rewardsText(h, first.rewards)}</b>}
          <p className="hub-text">{now ? "You are in this tournament." : last ? `Last time you came in at place ${last.place} of ${last.players}.` : cup.entry ? "There is a price to enter." : "Entry is free."}</p>
        </div>
        <Go small onClick={() => h.open({ type: "tournaments" }, cup.id)} style={{ width: 360, height: 100 }}>
          {now ? "Continue" : "Join"}
        </Go>
      </div>
    </>
  );
}

function TrackBody({ track: t, points, given, until }: { track: Track; points: number; given: string[]; until: string | null }) {
  const h = useHub();
  const now = onTrack(t, points);
  const n = now.steps.length;
  const how = [t.perWin && `${t.perWin} for a win`, t.perLoss && `${t.perLoss} for a loss`, t.perMatch && `${t.perMatch} for every match`, t.perQuest && `${t.perQuest} for every quest`].filter(Boolean).join(", ");
  return (
    <>
      <Top name={t.name} text={t.description} picture={SCENES.find((s) => s.id === "peak")!.url}>
        <div className="track-now">
          <span>
            {now.level} of {n} prizes
          </span>
          <span>{now.next ? `${num(points)} / ${num(now.need)} points` : `${num(points)} points`}</span>
        </div>
        <Bar part={now.part} label="Way to the next prize" />
      </Top>
      <div className="hub-scroll event-track" tabIndex={0} role="group" aria-label={`Prizes of ${t.name}`}>
        <ol>
          {now.steps.map((s, i) => {
            const got = given.includes(s.id) || s.points <= points;
            const r = s.rewards?.[0];
            return (
              <li key={s.id} className={got ? "got" : s === now.next ? "next" : "far"} title={rewardsText(h, s.rewards)} aria-label={`${s.points} points: ${rewardsText(h, s.rewards) || "nothing"}${got ? ", yours" : ""}`}>
                <span className="sq">{r ? <RewardArt reward={r} size={100} /> : null}</span>
                <span className="pip">
                  <b>{got ? "✓" : i + 1}</b>
                </span>
                <small>{num(s.points)}</small>
              </li>
            );
          })}
        </ol>
      </div>
      <div className="event-foot">
        <p className="hub-text">
          {how && `Points: ${how}. `}
          Prizes are yours the moment you reach them. {until && `${until}.`}
        </p>
        <Cta hot onClick={() => h.go("play")} style={{ minWidth: 176 }}>
          Play
        </Cta>
      </div>
    </>
  );
}

function UnlocksBody() {
  const h = useHub();
  return (
    <div className="hub-scroll event-main unlocks-page">
      <h2>{hasUnlockPacks(h.snap.rules) ? "Codes and Unlock Packs" : hasBonusCodes(h.snap.rules) ? "Bonus codes" : "Codes"}</h2>
      <UnlocksView big snap={h.snap} cards={h.cards} progress={h.data.progress} onRedeem={h.driver.redeemCode} onOpen={h.driver.openUnlockPack} store={h.driver.store} onChange={() => void h.act(async () => newsMayHaveCome())} />
    </div>
  );
}

function GiftsBody() {
  const h = useHub();
  const login = h.snap.rules.live!.login!;
  const me = h.data.progress!.live!.login!;
  const days = login.days ?? [];
  const all = me.taken >= days.length;
  // After the last gift the first is next, where the calendar starts again.
  const today = rewardsText(h, days[all ? 0 : me.taken]?.rewards);
  const take = () => void h.act(h.driver.takeGift, giftTaken(today)).then((ok) => ok && newsMayHaveCome());
  if (ownGifts(h.snap.rules)) return <GiftsScreen snap={h.snap} cards={h.cards} state={me} busy={h.busy} onTake={take} gameName={h.gameName} profile={h.profile} ownership={h.data.packs?.cards} run={h.run} />;
  return (
    <>
      <Top name={login.name || "Daily gifts"} text={login.inARow ? "A gift for every day you play. Missing a day starts again from the first." : "A gift for every day you play."} picture={SCENES.find((s) => s.id === "morning")!.url} />
      <div className="hub-scroll event-main">
        <ol className="event-days">
          {days.map((d, i) => (
            <li key={i} className={i < me.taken ? "got" : i === me.taken && me.ready ? "next" : "far"} title={rewardsText(h, d.rewards)}>
              <b>Day {i + 1}</b>
              {d.rewards?.[0] ? <RewardArt reward={d.rewards[0]} size={84} /> : <span />}
              {i < me.taken && <span className="tick">✓</span>}
            </li>
          ))}
        </ol>
      </div>
      <div className="event-foot">
        <p className="hub-text">{me.ready ? `Today: ${today || "nothing"}.` : all && !login.again ? "You have every gift." : `Tomorrow: ${today || "nothing"}.`}</p>
        <Go small disabled={!me.ready || h.busy} onClick={take} style={{ width: 360, height: 100 }}>
          {me.ready ? "Take it" : "Taken"}
        </Go>
      </div>
    </>
  );
}
