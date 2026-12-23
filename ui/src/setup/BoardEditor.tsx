// Game setup, Rules, Lanes and grid: the spaces cards stand on.
import type { BoardRules, GameRules, SetupSnapshot } from "../api/types";
import { Check, NumberInput } from "./controls";

const within = (n: number | null, min: number, max: number) => Math.max(min, Math.min(max, Math.round(n ?? min)));

/** Zones that can be the board: Play zones, and for lanes one of each player's. */
const boardZones = (rules: GameRules, layout: BoardRules["layout"]) => rules.zones.filter((z) => z.role === "play" && (layout === "grid" || !z.shared));

export function newBoard(rules: GameRules, layout: BoardRules["layout"]): BoardRules {
  const zone = boardZones(rules, layout)[0]?.id ?? "";
  return layout === "lanes" ? { layout, zone, columns: 3, rows: 1 } : { layout, zone, columns: 5, rows: 5, placement: { kind: "ownRows", rows: 1 } };
}

export function boardSummary(rules: GameRules): string {
  const b = rules.board;
  if (!b) return "none: cards lie in rows";
  return b.layout === "lanes" ? `${b.columns} lanes, ${b.rows} space${b.rows === 1 ? "" : "s"} each` : `a ${b.columns} by ${b.rows} grid`;
}

export function BoardEditor({ rules, snap, disabled, onChange }: { rules: GameRules; snap: SetupSnapshot; disabled?: boolean; onChange: (board: BoardRules | undefined) => void }) {
  const b = rules.board;
  const set = (patch: Partial<BoardRules>) => {
    const next = { ...b!, ...patch };
    if (!next.names?.some((n) => n.trim())) delete next.names;
    if (!next.cardTypes?.length) delete next.cardTypes;
    if (!next.placement || next.placement.kind === "anywhere") delete next.placement;
    if (!next.diagonals) delete next.diagonals;
    onChange(next);
  };
  const zones = b ? boardZones(rules, b.layout) : [];
  const setName = (i: number, name: string) => set({ names: Array.from({ length: b!.columns }, (_, k) => (k === i ? name : (b!.names?.[k] ?? ""))) });
  const placement = b?.placement ?? { kind: "anywhere" as const };
  return (
    <div className="stack">
      <p className="muted small">Cards can stand on spaces of a board. Abilities and attacks can then ask where a card stands: in the same lane, opposite, next to this card, or within a number of spaces.</p>
      <label>
        Board
        <select aria-label="Board" value={b?.layout ?? ""} disabled={disabled} onChange={(e) => onChange(e.target.value ? newBoard(rules, e.target.value as BoardRules["layout"]) : undefined)}>
          <option value="">None: cards lie in rows</option>
          <option value="lanes">Lanes: columns both sides share</option>
          <option value="grid">Grid: one board of squares</option>
        </select>
      </label>
      {b && (
        <>
          <div className="row wrap">
            <label>
              Zone on the board
              <select value={b.zone} disabled={disabled} onChange={(e) => set({ zone: e.target.value })}>
                {!zones.some((z) => z.id === b.zone) && <option value={b.zone}>{b.zone ? `${b.zone} (can't be used)` : "Choose…"}</option>}
                {zones.map((z) => (
                  <option key={z.id} value={z.id}>
                    {z.name}
                  </option>
                ))}
              </select>
            </label>
            {b.layout === "lanes" ? (
              <>
                <NumberInput label="Lanes" value={b.columns} min={2} max={7} disabled={disabled} onChange={(v) => set({ columns: within(v, 2, 7), names: b.names?.slice(0, within(v, 2, 7)) })} />
                <NumberInput label="Spaces for each player in a lane" value={b.rows} min={1} max={4} disabled={disabled} onChange={(v) => set({ rows: within(v, 1, 4) })} />
              </>
            ) : (
              <>
                <NumberInput label="Columns" value={b.columns} min={2} max={8} disabled={disabled} onChange={(v) => set({ columns: within(v, 2, 8) })} />
                <NumberInput label="Rows" value={b.rows} min={2} max={8} disabled={disabled} onChange={(v) => set({ rows: within(v, 2, 8) })} />
              </>
            )}
            <Check label="Corners count as next to each other" checked={!!b.diagonals} disabled={disabled} onChange={(diagonals) => set({ diagonals })} />
          </div>
          {zones.length === 0 && (
            <p className="notice notice-warning small">{b.layout === "lanes" ? "Lanes need a zone with the Play role that each player has their own of." : "A grid needs a zone with the Play role."} Add one under Zones.</p>
          )}
          {b.layout === "lanes" && (
            <div className="row wrap" role="group" aria-label="Lane names">
              {Array.from({ length: b.columns }, (_, i) => (
                <label key={i}>
                  Name of lane {i + 1}
                  <input className="narrow" value={b.names?.[i] ?? ""} maxLength={30} placeholder={`Lane ${i + 1}`} disabled={disabled} onChange={(e) => setName(i, e.target.value)} />
                </label>
              ))}
            </div>
          )}
          <div className="row wrap">
            <label>
              Cards can be played to
              <select
                value={placement.kind}
                disabled={disabled}
                onChange={(e) => set({ placement: e.target.value === "ownRows" ? { kind: "ownRows", rows: 1 } : { kind: e.target.value as "anywhere" | "nextToOwn" } })}
              >
                <option value="anywhere">{b.layout === "lanes" ? "Any free space on their own side" : "Any free space"}</option>
                {(b.layout === "grid" || placement.kind === "ownRows") && <option value="ownRows">The rows at their own edge</option>}
                <option value="nextToOwn">Next to a card they control (the first at their own edge)</option>
              </select>
            </label>
            {placement.kind === "ownRows" && <NumberInput label="How many rows" value={placement.rows} min={1} max={8} disabled={disabled} onChange={(v) => set({ placement: { kind: "ownRows", rows: within(v, 1, 8) } })} />}
          </div>
          <fieldset>
            <legend>Which cards stand on spaces</legend>
            <p className="muted small">Tick none to put every card in the zone on a space. Attached cards lie under the card they are on.</p>
            <div className="row wrap">
              {snap.cardTypes.map((t) => (
                <Check
                  key={t.id}
                  label={t.name}
                  checked={!!b.cardTypes?.includes(t.id)}
                  disabled={disabled}
                  onChange={(on) => set({ cardTypes: on ? [...(b.cardTypes ?? []), t.id] : b.cardTypes?.filter((x) => x !== t.id) })}
                />
              ))}
            </div>
          </fieldset>
          <p className="muted small">
            One card fits on each space. To let cards move, give them (or their card type) a Move ability: the ability library has one, and you set its cost and how far it goes. Without a Move ability cards stay where they were played.
          </p>
        </>
      )}
    </div>
  );
}
