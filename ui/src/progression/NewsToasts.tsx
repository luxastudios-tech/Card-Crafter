// "Achievement reached": what the player was just given, for a few seconds
// in the corner. Other screens say when to look with `newsMayHaveCome()`.
import { useCallback, useEffect, useState } from "react";
import type { Card, SetupSnapshot } from "../api/types";
import { RewardChips } from "./GoalsView";
import type { News } from "./goalTypes";

const EVENT = "homebrew:progress";
const SHOWN_MS = 9000;
export const newsMayHaveCome = () => window.dispatchEvent(new Event(EVENT));

const TITLES: Record<News["kind"], string> = { match: "Match reward", achievement: "Achievement reached", quest: "Quest done", tournament: "Tournament finished", campaign: "Battle won", run: "Run over" };

export function NewsToasts({ snap, cards, take }: { snap: SetupSnapshot; cards: Map<string, Card>; take: () => Promise<News[]> }) {
  const [shown, setShown] = useState<{ key: number; news: News }[]>([]);
  const look = useCallback(async () => {
    const got = await take().catch(() => []);
    if (!got.length) return;
    const from = Date.now() + Math.random();
    setShown((s) => [...s, ...got.map((news, i) => ({ key: from + i, news }))].slice(-6));
  }, [take]);
  useEffect(() => {
    void look();
    const on = () => void look();
    window.addEventListener(EVENT, on);
    return () => window.removeEventListener(EVENT, on);
  }, [look]);
  // The oldest leaves first, each after its own time on screen.
  const oldest = shown[0]?.key;
  useEffect(() => {
    if (oldest === undefined) return;
    const t = setTimeout(() => setShown((s) => s.filter((x) => x.key !== oldest)), SHOWN_MS / Math.max(1, Math.min(3, shown.length)));
    return () => clearTimeout(t);
  }, [oldest]);
  return (
    <ul className="news-toasts" role="status" aria-label="News">
      {shown.map(({ key, news }) => (
        <li key={key} className={`news-toast ${news.kind}`}>
          <button type="button" className="link" aria-label="Dismiss" onClick={() => setShown((s) => s.filter((x) => x.key !== key))}>
            ×
          </button>
          <span className="small">{TITLES[news.kind]}</span>
          {news.name && <strong>{news.name}</strong>}
          <RewardChips rewards={news.rewards} snap={snap} cards={cards} />
        </li>
      ))}
    </ul>
  );
}
