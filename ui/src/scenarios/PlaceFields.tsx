// Where a placed card stands on the board (lanes or a grid), and whether it
// came into play this turn (which matters to the combat system).
import type { BoardSpace, MatchView, SetupSnapshot } from "../api/types";
import { sameSpace, spaceRows, spaceWords } from "../table/board";
import type { Place, ScenarioCard } from "./model";

function board(snap: SetupSnapshot): NonNullable<MatchView["board"]> | undefined {
  const b = snap.rules.board;
  if (!b) return undefined;
  const names = Array.from({ length: b.columns }, (_, i) => b.names?.[i]?.trim() || `Lane ${i + 1}`);
  return { zone: b.zone, layout: b.layout, columns: b.columns, rows: b.rows, names: b.layout === "lanes" ? names : [] };
}

/** The spaces a card in a place of the scenario can stand on; none when it doesn't stand on the board. */
function spacesFor(c: ScenarioCard, at: Place, typeId: string | undefined, snap: SetupSnapshot): BoardSpace[] {
  const b = board(snap);
  const types = snap.rules.board?.cardTypes ?? [];
  if (!b || b.zone !== at.zone.id || c.attachedTo !== undefined || (types.length > 0 && !types.includes(typeId ?? ""))) return [];
  if (b.layout === "grid") return spaceRows(b, 0, null).flat();
  return spaceRows(b, at.player ?? 0, at.player).flat().map((s) => (at.player === null ? { column: s.column, row: s.row } : s));
}

/** A space of the game's board in words. */
export function spaceName(snap: SetupSnapshot, to: BoardSpace): string {
  const b = board(snap);
  return b ? spaceWords(b, to) : "a space";
}

/** A card's space in words, for its caption. */
export function placeText(c: ScenarioCard, snap: SetupSnapshot): string | undefined {
  const b = board(snap);
  return b && c.place && c.zone === b.zone && c.attachedTo === undefined ? spaceWords(b, c.place) : undefined;
}

export function PlaceFields({ c, cards, at, typeId, snap, disabled, onChange }: { c: ScenarioCard; cards: ScenarioCard[]; at: Place; typeId: string | undefined; snap: SetupSnapshot; disabled: boolean; onChange: (patch: Partial<ScenarioCard>) => void }) {
  const b = board(snap);
  const spaces = spacesFor(c, at, typeId, snap);
  const taken = cards.filter((x) => x !== c && x.zone === c.zone && x.attachedTo === undefined).map((x) => x.place);
  const now = spaces.findIndex((s) => sameSpace(s, c.place));
  return (
    <>
      {b && spaces.length > 0 && (
        <label>
          Stands on
          <select aria-label="Stands on" disabled={disabled || (c.copies ?? 1) > 1} value={now} onChange={(e) => onChange({ place: spaces[Number(e.target.value)] })}>
            <option value={-1}>The first free space</option>
            {spaces.map((s, i) => (
              <option key={i} value={i} disabled={taken.some((t) => sameSpace(t, s))}>
                {spaceWords(b, s)}
              </option>
            ))}
          </select>
        </label>
      )}
      {snap.rules.combat?.system && at.zone.role === "play" && (
        <label className="check">
          <input type="checkbox" checked={!!c.justArrived} disabled={disabled} onChange={(e) => onChange({ justArrived: e.target.checked })} />
          Came into play this turn
        </label>
      )}
    </>
  );
}
