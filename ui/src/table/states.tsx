// The match-wide states (weather, day and night, a threat level) as the
// table shows them: one chip per state, with what it does as its tooltip.
import type { MatchCommand, MatchView } from "../api/types";

export function StatesBar({ view, act }: { view: MatchView; act?: (c: MatchCommand) => void }) {
  if (!view.states?.length) return null;
  return (
    <ul className="match-states" aria-label="Match states">
      {view.states.map((s) => (
        <li key={s.id} title={s.description || undefined} style={s.color ? { borderColor: s.color } : undefined}>
          <span className="match-state-dot" aria-hidden="true" style={s.color ? { background: s.color } : undefined} />
          <span className="match-state-name">{s.name}</span> <strong>{s.text}</strong>
          {act && (
            <>
              <button type="button" className="icon" aria-label={`Move ${s.name} back`} title={`Move ${s.name} back`} onClick={() => act({ type: "setState", state: s.id, value: s.number - 1 })}>
                −
              </button>
              <button type="button" className="icon" aria-label={`Move ${s.name} on`} title={`Move ${s.name} on`} onClick={() => act({ type: "setState", state: s.id, value: s.number + 1 })}>
                +
              </button>
            </>
          )}
        </li>
      ))}
    </ul>
  );
}
