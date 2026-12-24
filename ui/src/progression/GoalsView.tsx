// Achievements and quests as a player sees them.
import { useEffect, useState } from "react";
import { assetUrl } from "../api/client";
import type { Card, SetupSnapshot } from "../api/types";
import { clock } from "../shop/dates";
import { formatDate } from "../components/ui";
import { goalText, rewardText } from "./goals";
import type { Goal, GoalView, ProgressView, Reward } from "./goalTypes";

/** "5 hours", "3 days": the time until a day begins, by this computer's clock. */
export function timeUntil(when: Date, now = new Date()): string {
  const minutes = Math.max(1, Math.ceil((when.getTime() - now.getTime()) / 60000));
  const [n, unit] = minutes < 60 ? [minutes, "minute"] : minutes < 60 * 48 ? [Math.round(minutes / 60), "hour"] : [Math.round(minutes / 1440), "day"];
  return `${n} ${unit}${n === 1 ? "" : "s"}`;
}
/** When new daily (or weekly) quests come: midnight, or midnight before Monday. */
export function nextQuests(week: boolean, now = new Date()): Date {
  const days = week ? 7 - ((now.getDay() + 6) % 7) : 1;
  return new Date(now.getFullYear(), now.getMonth(), now.getDate() + days);
}

export function RewardChips({ rewards, snap, cards }: { rewards: Reward[] | undefined; snap: SetupSnapshot; cards: Map<string, Card> }) {
  if (!rewards?.length) return null;
  return (
    <ul className="reward-chips" aria-label="Reward">
      {rewards.map((r, i) => (
        <li key={i} className="badge">
          {rewardText(snap.rules, r, (id) => cards.get(id)?.name)}
        </li>
      ))}
    </ul>
  );
}

export function GoalRow({ goal, state, snap, cards }: { goal: Goal; state: GoalView; snap: SetupSnapshot; cards: Map<string, Card> }) {
  const done = !!state.done;
  return (
    <li className={`goal${done ? " done" : ""}`} aria-label={goal.name}>
      {goal.iconAssetId ? <img className="goal-icon" src={assetUrl(goal.iconAssetId)} alt="" /> : <span className="goal-icon goal-medal" aria-hidden />}
      <div className="goal-body">
        <strong>{goal.name}</strong>
        <span className="small">{goal.description || goalText(goal, snap, (id) => cards.get(id)?.name)}</span>
        {done ? (
          <span className="small goal-done">Done{state.done ? `, ${formatDate(state.done)}` : ""}</span>
        ) : (
          <span className="row goal-progress">
            <progress max={state.target} value={state.n} aria-label={`${goal.name}: ${state.n} of ${state.target}`} />
            <span className="small">
              {state.n} / {state.target}
            </span>
          </span>
        )}
      </div>
      <RewardChips rewards={goal.rewards} snap={snap} cards={cards} />
    </li>
  );
}

export function GoalsView({ snap, cards, progress }: { snap: SetupSnapshot; cards: Map<string, Card>; progress: ProgressView }) {
  const p = snap.rules.progression ?? {};
  const [now, setNow] = useState(clock);
  useEffect(() => {
    const t = setInterval(() => setNow(clock()), 60000);
    return () => clearInterval(t);
  }, []);
  const rows = (goals: Goal[] | undefined, states: GoalView[]) => states.flatMap((s) => (goals ?? []).filter((g) => g.id === s.id).map((g) => ({ g, s })));
  const achievements = rows(p.achievements, progress.achievements);
  // Reached goals go last, in each list's own order.
  const open = achievements.filter((x) => !x.s.done && !x.g.secret);
  const reached = achievements.filter((x) => x.s.done);
  const secrets = achievements.filter((x) => !x.s.done && x.g.secret).length;
  const quests = (title: string, week: boolean, list: { g: Goal; s: GoalView }[]) =>
    list.length > 0 && (
      <section className="stack" aria-label={title}>
        <div className="row">
          <h3>{title}</h3>
          <span className="small muted">New ones in {timeUntil(nextQuests(week, now), now)}</span>
        </div>
        <ul className="goal-list">
          {list.map(({ g, s }) => (
            <GoalRow key={g.id} goal={g} state={s} snap={snap} cards={cards} />
          ))}
        </ul>
      </section>
    );
  const daily = rows(p.quests?.daily, progress.daily);
  const weekly = rows(p.quests?.weekly, progress.weekly);
  return (
    <div className="stack goals" aria-label="Achievements and quests">
      {quests("Daily quests", false, daily)}
      {quests("Weekly quests", true, weekly)}
      {achievements.length > 0 && (
        <section className="stack" aria-label="Achievements">
          <div className="row">
            <h3>Achievements</h3>
            <span className="small muted">
              {reached.length} of {achievements.length} reached
              {secrets > 0 ? `, ${secrets} secret` : ""}
            </span>
          </div>
          <ul className="goal-list">
            {[...open, ...reached].map(({ g, s }) => (
              <GoalRow key={g.id} goal={g} state={s} snap={snap} cards={cards} />
            ))}
          </ul>
        </section>
      )}
      {daily.length + weekly.length + achievements.length === 0 && <p className="muted">This game has no achievements or quests.</p>}
    </div>
  );
}
