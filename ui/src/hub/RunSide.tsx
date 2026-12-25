// Beside a run: what the player still has, its upgrades and its deck, or
// before it starts, what the wins are worth.
import type { CurrentView, Run, Upgrade } from "../runs/types";
import { Bar, num, rewardsText } from "./bits";
import { useHub } from "./context";
import { cardPicture } from "./ways";

export interface RunSideProps {
  run: Run;
  current: CurrentView | null;
  best?: number;
  /** What carries over from fight to fight. */
  resource?: string;
  upgrades: { u: Upgrade; n: number; text: string }[];
  busy: boolean;
  onGiveUp: () => void;
}

export function RunSide({ run, current: c, best, resource, upgrades, busy, onGiveUp }: RunSideProps) {
  const h = useHub();
  const wins = c?.wins ?? best ?? 0;
  const prizes = [...(run.prizes ?? [])].filter((p) => p.rewards.length).sort((a, b) => a.wins - b.wins);
  const deck = [...(c?.deck ?? [])].sort((a, b) => (h.cards.get(a.cardId)?.name ?? "").localeCompare(h.cards.get(b.cardId)?.name ?? ""));
  const kept = c?.kept;
  return (
    <>
      <div className="side-count">
        <b>
          {wins} <small>of {run.fights}</small>
        </b>
        <span>{c ? (wins === 1 ? "fight won" : "fights won") : best === undefined ? "Not tried yet" : best >= run.fights ? "You finished it" : "Your best run"}</span>
        <Bar part={wins / Math.max(1, run.fights)} height={12} label={c ? "Fights won" : "Best run"} />
      </div>
      {kept && (
        <div className="side-kept">
          <span>
            <b>{resource}</b>
            <b>
              {num(kept.left ?? kept.full)}
              {kept.full ? ` / ${num(kept.full)}` : ""}
            </b>
          </span>
          {kept.full > 0 && <Bar part={(kept.left ?? kept.full) / kept.full} height={16} label={resource ?? "Left"} />}
        </div>
      )}
      {upgrades.length > 0 && (
        <>
          <h2 className="hub-sec">Upgrades</h2>
          <ul className="side-upgrades" aria-label="Your upgrades">
            {upgrades.map(({ u, n, text }) => (
              <li key={u.id}>
                <b>
                  {u.name}
                  {n > 1 ? ` × ${n}` : ""}
                </b>
                <em>{text}</em>
              </li>
            ))}
          </ul>
        </>
      )}
      {c ? (
        <>
          <h2 className="hub-sec">Your deck ({deck.reduce((n, e) => n + e.count, 0)})</h2>
          <ul className="hub-scroll side-deck" aria-label="Cards in the deck" tabIndex={0}>
            {deck.map((e) => {
              const card = h.cards.get(e.cardId);
              const picture = cardPicture(card, h.snap);
              return (
                <li key={e.cardId} className="decks-line">
                  {picture && <i className="strip" style={{ backgroundImage: `url("${picture}")` }} />}
                  <span className="n">{e.count}</span>
                  <b>{card?.name ?? "A missing card"}</b>
                </li>
              );
            })}
          </ul>
          <button type="button" className="hub-link" disabled={busy} onClick={onGiveUp}>
            Give up
          </button>
        </>
      ) : (
        prizes.length > 0 && (
          <>
            <h2 className="hub-sec">Prizes</h2>
            <ul className="hub-scroll side-prizes" aria-label="Prizes" tabIndex={0}>
              {prizes.map((p) => (
                <li key={p.wins} className={wins >= p.wins ? "got" : undefined}>
                  <i>{p.wins}</i>
                  <span>{rewardsText(h, p.rewards)}</span>
                </li>
              ))}
            </ul>
          </>
        )
      )}
    </>
  );
}
