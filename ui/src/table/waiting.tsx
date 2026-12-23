// What a match keeps for later: steps waiting for their moment, and what a
// card remembers.
import type { MatchCardView, MatchView } from "../api/types";

export function WaitingList({ view }: { view: MatchView }) {
  if (!view.later?.length) return null;
  const name = (w: NonNullable<MatchView["later"]>[number]) => {
    const card = view.zones.flatMap((z) => z.cards ?? []).find((c) => c.instance === w.source);
    return card && !card.hidden ? card.name : `Player ${w.controller + 1}'s card`;
  };
  return (
    <details className="small" aria-label="Waiting to happen">
      <summary>Waiting to happen ({view.later.length})</summary>
      <ul>
        {view.later.map((w) => (
          <li key={w.id}>
            {name(w)}
            {w.ability ? ` (${w.ability})` : ""}: {w.when}
          </li>
        ))}
      </ul>
    </details>
  );
}

export function RememberedLine({ card }: { card: MatchCardView }) {
  if (!card.memory?.length) return null;
  return (
    <p className="small">
      Remembers:{" "}
      {card.memory.map((m) => (
        <span key={m.key} className="badge">
          {m.key.replace(/_/g, " ")}: {m.text}
        </span>
      ))}
    </p>
  );
}
