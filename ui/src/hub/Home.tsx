// Home: the news banners, what is on, today's gift and quests, the way to
// the next prize, and the Play button.
import { useEffect, useRef, useState } from "react";
import { assetUrl } from "../api/client";
import { motionOn } from "../frontend/motion";
import { actionAvailable } from "../frontend/model";
import { goalText } from "../progression/goals";
import type { Goal, GoalView, Reward } from "../progression/goalTypes";
import { newsMayHaveCome } from "../progression/NewsToasts";
import { timeLeft, whenText } from "../shop/dates";
import { hasGifts } from "../live/model";
import { ArtBox, Arrow, Bar, cx, Go, num, rewardsText, sceneFor } from "./bits";
import { Ask } from "./Ask";
import { useHub, type HubPlace } from "./context";
import { rewardArt } from "./goods";
import { popupsToday, USUAL_SECONDS } from "./model";
import { PopupBanner } from "./PopupBanner";
import { CHEST, STAR } from "./scenes";
import type { Popup } from "./types";
import { onTrack } from "./ways";

export function Home() {
  const h = useHub();
  const popups = popupsToday(h.front.popups);
  const tiles = useOngoing().slice(0, 3);
  return (
    <>
      <h1 className="hub-hidden">Home</h1>
      <div className="home-top">
        {popups.length > 0 && <Banners list={popups} />}
        {tiles.length > 0 && (
          <section className="home-events" aria-label="Ongoing events">
            {tiles.map((t) => (
              <button key={t.id} type="button" className="hub-tile" onClick={() => h.go("events", t.place)}>
                <i className="art" style={{ backgroundImage: `url("${t.picture}")` }} />
                <span className="cap">
                  <b>{t.name}</b>
                  <em>{t.line}</em>
                </span>
              </button>
            ))}
          </section>
        )}
      </div>
      <div className="home-foot">
        <Today />
        <TrackShortcut />
        <Go onClick={() => h.go("play")} style={{ width: 330, height: 108 }}>
          Play
        </Go>
      </div>
    </>
  );
}

export interface Ongoing {
  id: string;
  name: string;
  line: string;
  picture: string;
  place: HubPlace;
}

/** What is going on: events, runs and tournaments. */
export function useOngoing(): Ongoing[] {
  const { snap, data } = useHub();
  const r = snap.rules;
  const events = (data.progress?.live?.events ?? []).flatMap((v): Ongoing[] => {
    const e = r.live?.events?.find((x) => x.id === v.id);
    if (!e) return [];
    const left = v.on ? timeLeft(v.dates) : whenText(v.dates);
    return [{ id: e.id, name: e.banner.title || e.name, line: e.items?.length ? `Event shop open${left ? `, ${left[0].toLowerCase()}${left.slice(1)}` : ""}` : left || "On now", picture: e.banner.imageAssetId ? assetUrl(e.banner.imageAssetId) : sceneFor(e.id), place: { at: e.id } }];
  });
  const runs = (r.campaigns?.runs ?? []).map((x): Ongoing => {
    const on = data.runs?.current?.run === x.id ? data.runs.current : null;
    const best = data.runs?.best[x.id] ?? 0;
    return { id: x.id, name: x.name, line: on ? `Your run goes on: ${wins(on.wins)}` : best ? `Best run so far: ${wins(best)}` : `Win ${x.fights} fights with one deck`, picture: x.imageAssetId ? assetUrl(x.imageAssetId) : sceneFor(x.id), place: { at: x.id } };
  });
  const cups = (r.progression?.tournaments ?? []).map((x): Ongoing => ({ id: x.id, name: x.name, line: data.tournaments?.current?.id === x.id ? "You are in it" : `${x.players} players, ${x.format === "bracket" ? "one winner" : "everyone meets everyone"}`, picture: x.imageAssetId ? assetUrl(x.imageAssetId) : sceneFor(x.id), place: { at: x.id } }));
  return [...events, ...runs, ...cups];
}
export const wins = (n: number) => `${n} ${n === 1 ? "win" : "wins"}`;

function Banners({ list }: { list: Popup[] }) {
  const h = useHub();
  const [at, setAt] = useState(0);
  const [link, setLink] = useState<Popup | null>(null);
  const held = useRef(false);
  const i = Math.min(at, list.length - 1);
  const seconds = h.front.popups?.seconds ?? USUAL_SECONDS;
  useEffect(() => {
    if (list.length < 2 || !motionOn()) return;
    // `at` restarts the wait, so a banner picked by hand gets its full time.
    const t = setInterval(() => !held.current && setAt((n) => (Math.min(n, list.length - 1) + 1) % list.length), seconds * 1000);
    return () => clearInterval(t);
  }, [list.length, seconds, at]);
  const hold = (on: boolean) => () => {
    held.current = on;
  };
  const step = (d: number) => setAt((i + d + list.length) % list.length);
  const works = (p: Popup) => !!p.link || (!!p.go && actionAvailable(p.go, h.snap));
  return (
    <section className="home-banners" aria-label="News" aria-roledescription="carousel" onMouseEnter={hold(true)} onMouseLeave={hold(false)} onFocus={hold(true)} onBlur={hold(false)}>
      {list.map((p, n) => (
        <div key={p.id} className={cx("home-slide", n === i && "on")} role="group" aria-label={p.title} inert={n !== i || undefined}>
          <PopupBanner popup={works(p) ? p : { ...p, button: undefined }} snap={h.snap} cards={h.cards} onGo={() => (p.link ? setLink(p) : p.go && h.run(p.go))} />
        </div>
      ))}
      {list.length > 1 && (
        <>
          <button type="button" className="hub-arrow left" aria-label="Previous" onClick={() => step(-1)}>
            <Arrow left />
          </button>
          <button type="button" className="hub-arrow right" aria-label="Next" onClick={() => step(1)}>
            <Arrow />
          </button>
          <div className="home-dots">
            {list.map((p, n) => (
              <button key={p.id} type="button" aria-label={`Show ${p.title}`} aria-current={n === i || undefined} onClick={() => setAt(n)}>
                <i />
              </button>
            ))}
          </div>
        </>
      )}
      {link && (
        <div className="home-over">
          <Ask
            title="Open a web page?"
            text="This opens in your web browser, outside the game:"
            yes="Open it"
            onNo={() => setLink(null)}
            onYes={() => {
              setLink(null);
              void h.act(() => h.driver.openLink(link.id));
            }}
          >
            <p className="hub-address">{link.link}</p>
          </Ask>
        </div>
      )}
    </section>
  );
}

/** What a player reads after taking a gift; some days have none. */
export const giftTaken = (gift: string) => (gift ? `${gift}, for you.` : "A day off: there is no gift today.");

/** Today's gift and quests, each a round picture filling up. */
function Today() {
  const h = useHub();
  const { snap, data } = h;
  const rules = snap.rules;
  const login = data.progress?.live?.login;
  const days = rules.live?.login?.days ?? [];
  const quests = rules.progression?.quests;
  const rows = (goals: Goal[] | undefined, states: GoalView[] | undefined) => (states ?? []).flatMap((s) => (goals ?? []).filter((g) => g.id === s.id).map((g) => ({ g, s })));
  const list = [...rows(quests?.daily, data.progress?.daily), ...rows(quests?.weekly, data.progress?.weekly)].slice(0, hasGifts(rules) ? 3 : 4);
  // After the last gift the first is next, where the calendar starts again.
  const day = login ? (login.taken < days.length ? login.taken : rules.live?.login?.again ? 0 : days.length - 1) : 0;
  const all = !!login && !login.ready && login.taken >= days.length && !rules.live?.login?.again;
  const gift = rewardsText(h, days[day]?.rewards);
  if (!login && !list.length) return <span />;
  return (
    <section className="home-goals" aria-label="Daily rewards and quests">
      {login && days.length > 0 && (
        <Round
          name={rules.live?.login?.name || "Daily gift"}
          line={login.ready ? "Ready to open" : all ? "All taken" : "Back tomorrow"}
          part={login.ready ? 1 : 0}
          picture={<img src={CHEST} alt="" draggable={false} />}
          mark={login.ready ? "Open" : "✓"}
          state={login.ready ? "ready" : "done"}
          title={login.ready ? gift || "A day off" : "Collected"}
          text={login.ready ? `Day ${day + 1}. A new gift waits every day.` : all ? "You have every gift." : `Tomorrow: ${gift || "a day off"}.`}
          onClick={() => (login.ready ? void h.act(h.driver.takeGift, giftTaken(gift)).then((ok) => ok && newsMayHaveCome()) : h.go("events", { at: "gifts" }))}
        />
      )}
      {list.map(({ g, s }) => (
        <Quest key={g.id} goal={g} state={s} />
      ))}
    </section>
  );
}

function Quest({ goal: g, state: s }: { goal: Goal; state: GoalView }) {
  const h = useHub();
  const r: Reward | undefined = g.rewards?.[0];
  const n = r && ("amount" in r ? r.amount : "count" in r ? r.count : 0);
  const how = g.description || goalText(g, h.snap, (id) => h.cards.get(id)?.name);
  return <Round name={g.name} line={s.done ? "Done" : `${num(s.n)} / ${num(s.target)}`} part={s.done ? 1 : s.n / Math.max(1, s.target)} picture={r ? <ArtBox art={rewardArt(r, h.snap)} w={92} h={92} /> : <img src={STAR} alt="" />} mark={s.done ? "✓" : n && n > 1 ? num(n) : ""} state={s.done ? "done" : undefined} title={rewardsText(h, g.rewards) || g.name} text={how} onClick={() => h.go("profile", { at: "goals" })} />;
}

function Round({ name, line, part, picture, mark, state, title, text, onClick }: { name: string; line: string; part: number; picture: React.ReactNode; mark: string; state?: "ready" | "done"; title: string; text: string; onClick: () => void }) {
  const around = 2 * Math.PI * 63;
  return (
    <div className={cx("home-goal", state)}>
      <button type="button" onClick={onClick} aria-label={`${name}: ${line}. ${text} ${title}`}>
        <span className="ring">
          <svg width="138" height="138" viewBox="0 0 138 138" aria-hidden>
            <circle cx="69" cy="69" r="63" style={{ fill: "color-mix(in srgb, var(--night-round) 85.1%, transparent)", stroke: "var(--night-ring)" }} strokeWidth="7" />
            <circle cx="69" cy="69" r="63" fill="none" style={{ stroke: "var(--fire-ring)" }} strokeWidth="7" strokeDasharray={`${Math.min(1, part) * around} ${around}`} transform="rotate(-90 69 69)" />
            <circle cx="69" cy="69" r="56" fill="none" style={{ stroke: "color-mix(in srgb, var(--metal-76) 44%, transparent)" }} strokeWidth="1.5" />
          </svg>
          <span className="in">{picture}</span>
          <b>{mark}</b>
        </span>
        <strong>{name}</strong>
        <small>{line}</small>
      </button>
      <div className="home-tip" aria-hidden>
        <b>{title}</b>
        <span className="in">{picture}</span>
        <p>{text}</p>
      </div>
    </div>
  );
}

/** The way to the next prize; the track itself is on Events. */
function TrackShortcut() {
  const h = useHub();
  const v = h.data.progress?.live?.tracks[0];
  const t = v && h.snap.rules.live?.tracks?.find((x) => x.id === v.id);
  if (!t) return <span />;
  const at = onTrack(t, v.points);
  const prize = at.next?.rewards?.[0];
  return (
    <button type="button" className="home-track" onClick={() => h.go("events", { at: "tracks" })} aria-label={`${t.name}, open the reward track`}>
      <span className="star">
        <img src={STAR} alt="" draggable={false} />
        <b>{at.level}</b>
      </span>
      <span className="words">
        <strong>{t.name}</strong>
        <small>{at.next ? `Next: ${rewardsText(h, at.next.rewards) || "a step"}` : "Every prize is yours"}</small>
        <Bar part={at.part} />
        <em>{at.next ? `${num(v.points)} / ${num(at.need)} points` : `${num(v.points)} points`}</em>
      </span>
      {prize && <ArtBox art={rewardArt(prize, h.snap)} w={82} h={122} />}
    </button>
  );
}
