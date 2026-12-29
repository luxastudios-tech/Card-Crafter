// What an Unlock Pack can hold, for a player who has one or may buy one.
import type { ReactNode } from "react";
import type { Card, SetupSnapshot } from "../api/types";
import { rewardText } from "../progression/goals";
import type { Reward } from "../progression/goalTypes";
import { chanceOdds, oddsText } from "./unlocks";
import type { UnlockPack } from "./types";

/** Everything that is or may be in the pack, with how likely it is. */
export function Inside({ pack, snap, cards }: { snap: SetupSnapshot; cards: Map<string, Card>; pack: UnlockPack }) {
  const words = (r: Reward) => rewardText(snap.rules, r, (id) => cards.get(id)?.name);
  const chances = pack.draws ? (pack.chances ?? []) : [];
  const odds = chanceOdds(chances, pack.draws ?? 0);
  const n = Math.min(pack.draws ?? 0, chances.length);
  const parts: ReactNode[] = [];
  if (pack.rewards?.length) parts.push(<p key="always">Always: {pack.rewards.map(words).join(", ")}</p>);
  if (chances.length)
    parts.push(
      <div key="chances">
        <p>{pack.rewards?.length ? `And ${n} of these:` : `${n} of these:`}</p>
        <ul>
          {chances.map((c, i) => (
            <li key={i}>
              {words(c.reward)} <span>{oddsText(odds[i])}</span>
            </li>
          ))}
        </ul>
        <small>Things you have already are not drawn again, which makes the others likelier.</small>
      </div>,
    );
  if (!parts.length) return null;
  return (
    <details className="unlock-inside">
      <summary>What can be inside</summary>
      {parts}
    </details>
  );
}
