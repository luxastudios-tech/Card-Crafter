// The secret phase at the table: placing cards face down, and being ready.
import type { MatchCommand, MatchView } from "../api/types";

type Act = (cmd: MatchCommand, player?: number) => void;

/** Whether this player is still placing cards face down. */
export const isPlacing = (view: MatchView, player: number) => !!view.secret?.picking.includes(player) && !view.choice && !view.priority;

/** Whether a card in view is one of those placed face down. */
export const isPlaced = (view: MatchView, instance: number) => !!view.secret?.cards.includes(instance);

const cards = (n: number) => `${n} card${n === 1 ? "" : "s"}`;

/** The panel of a secret phase. `seat`: the player at the screen. */
export function SecretPanel({ view, seat, act, nameOf, busy = false }: { view: MatchView; seat: number; act: Act; nameOf: (p: number) => string; busy?: boolean }) {
  const s = view.secret;
  if (!s || view.status.type !== "playing") return null;
  const others = view.players.filter((p) => p.index !== seat && !p.outcome);
  const mine = view.zones.filter((z) => z.owner === seat).flatMap((z) => z.cards ?? []).filter((c) => isPlaced(view, c.instance));
  const placing = isPlacing(view, seat);
  return (
    <div className="panel bench-choice" role="region" aria-label="Place cards in secret">
      <strong>{s.shown ? "The placed cards are played" : placing ? "Place cards face down" : `${nameOf(seat)} is ready`}</strong>
      {placing && <p className="muted small">Play cards from your hand as usual{s.most > 0 ? ` (up to ${s.most})` : ""}. They stay hidden, and nothing is paid, until everyone is ready.</p>}
      {!s.shown && mine.length > 0 && (
        <ul className="plain-list small">
          {mine.map((c) => (
            <li key={c.instance} className="row">
              <span>{c.name}</span>
              {placing && (
                <button type="button" className="link small" disabled={busy} aria-label={`Take back ${c.name}`} onClick={() => act({ type: "takeBack", instance: c.instance }, seat)}>
                  Take back
                </button>
              )}
            </li>
          ))}
        </ul>
      )}
      <p className="muted small">{others.map((p) => `${nameOf(p.index)}: ${cards(s.placed[p.index] ?? 0)} face down${s.shown ? "" : s.picking.includes(p.index) ? ", still picking" : ", ready"}`).join(". ")}.</p>
      {placing && (
        <button type="button" className="primary" disabled={busy} onClick={() => act({ type: "pass" }, seat)}>
          {mine.length > 0 ? "I'm ready" : "Place nothing"}
        </button>
      )}
    </div>
  );
}
