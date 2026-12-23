// Extra resources and cards, at the start of a match and each turn.
import type { SetupSnapshot } from "../api/types";
import type { Handicap } from "../opponents/model";

type MapKey = "start" | "perTurn" | "startPools" | "perTurnPools";

export function BonusTable({ value: b = {}, snap, onChange, disabled }: { value: Handicap | undefined; snap: SetupSnapshot; onChange: (b: Handicap) => void; disabled?: boolean }) {
  const num = (label: string, now: number | undefined, set: (n: number) => void, min?: number) => (
    <input type="number" aria-label={label} value={now || ""} min={min} placeholder="0" disabled={disabled} onChange={(e) => set(Math.round(Number(e.target.value)) || 0)} />
  );
  const inMap = (key: MapKey, id: string, label: string) => num(label, b[key]?.[id], (n) => onChange({ ...b, [key]: { ...b[key], [id]: n } }));
  const row = (id: string, name: string, at: MapKey, each: MapKey) => (
    <tr key={id}>
      <td>{name}</td>
      <td>{inMap(at, id, `${name} at the start`)}</td>
      <td>{inMap(each, id, `${name} each turn`)}</td>
    </tr>
  );
  return (
    <table className="run-bonus">
      <thead>
        <tr>
          <th>Extra</th>
          <th>At the start</th>
          <th>Each turn</th>
        </tr>
      </thead>
      <tbody>
        {snap.resources.map((r) => row(r.id, r.name, "start", "perTurn"))}
        {snap.elements.filter((e) => e.data.pool).map((e) => row(e.id, `${e.name} in the pool`, "startPools", "perTurnPools"))}
        <tr>
          <td>Cards</td>
          <td>{num("Cards at the start", b.startCards, (n) => onChange({ ...b, startCards: Math.max(0, Math.min(20, n)) }), 0)}</td>
          <td>{num("Cards each turn", b.cardsPerTurn, (n) => onChange({ ...b, cardsPerTurn: Math.max(0, Math.min(20, n)) }), 0)}</td>
        </tr>
      </tbody>
    </table>
  );
}
