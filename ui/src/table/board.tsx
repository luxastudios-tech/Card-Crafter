// The board during a match: lanes or a grid, drawn from the viewer's side.
// Presentation only: which spaces a card can go to comes from the match.
import { useEffect, useRef, type CSSProperties, type ReactNode, type RefObject } from "react";
import type { BoardSpace, MatchCardView, MatchChoiceView, MatchView, MatchZoneView } from "../api/types";

type Board = NonNullable<MatchView["board"]>;

export const sameSpace = (a: BoardSpace | null | undefined, b: BoardSpace | null | undefined) => !!a && !!b && a.column === b.column && a.row === b.row && (a.side ?? null) === (b.side ?? null);

/**
 * The spaces of a board as rows from top to bottom, for a viewer in `seat`.
 * Lanes: the spaces of `side`, whose front row faces the other side. A grid
 * is turned so that the viewer's own edge is at the bottom.
 */
export function spaceRows(b: Board, seat: number, side: number | null): BoardSpace[][] {
  const range = (n: number) => Array.from({ length: n }, (_, i) => i);
  if (b.layout === "lanes") {
    const rows = range(b.rows).map((row) => range(b.columns).map((column) => ({ column, row, side })));
    return side === seat ? rows : rows.reverse();
  }
  switch (seat % 4) {
    case 1:
      return range(b.rows).map((r) => range(b.columns).map((c) => ({ column: b.columns - 1 - c, row: b.rows - 1 - r })));
    case 2:
      // Their edge is the left one.
      return range(b.columns).map((r) => range(b.rows).map((c) => ({ column: b.columns - 1 - r, row: c })));
    case 3:
      return range(b.columns).map((r) => range(b.rows).map((c) => ({ column: r, row: b.rows - 1 - c })));
    default:
      return range(b.rows).map((row) => range(b.columns).map((column) => ({ column, row })));
  }
}

/** A space in words. */
export function spaceWords(b: Board, s: BoardSpace, playerName?: (p: number) => string): string {
  if (b.layout === "grid") return `column ${s.column + 1}, row ${s.row + 1}`;
  const lane = b.names[s.column] ?? `Lane ${s.column + 1}`;
  const side = playerName && s.side !== undefined && s.side !== null ? ` of ${playerName(s.side)}` : "";
  return `${lane}${b.rows > 1 ? `, space ${s.row + 1}` : ""}${side}`;
}

/** The zones as the table draws them: a grid that is made of each player's own zone becomes one. */
export function tableZones(view: MatchView): MatchZoneView[] {
  const b = view.board;
  if (b?.layout !== "grid") return view.zones;
  const parts = view.zones.filter((z) => z.zone === b.zone);
  if (parts.length < 2) return view.zones;
  const whole: MatchZoneView = { ...parts[0], owner: null, count: parts.reduce((n, z) => n + z.count, 0), cards: parts.flatMap((z) => z.cards ?? []) };
  return [...view.zones.filter((z) => z.zone !== b.zone), whole];
}

export const onBoard = (view: MatchView, z: Pick<MatchZoneView, "zone">) => view.board?.zone === z.zone;

/** Where a card can be played. A player's view says so; without one (developer testing), every free space of its controller. */
export function playSpaces(view: MatchView, card: MatchCardView): BoardSpace[] {
  const b = view.board;
  if (!b) return [];
  if (view.actions) return view.actions.play.find((p) => p.instance === card.instance)?.spaces ?? [];
  const taken = view.zones.flatMap((z) => z.cards ?? []).map((c) => c.place);
  return spaceRows(b, card.controller, b.layout === "lanes" ? card.controller : null)
    .flat()
    .filter((s) => !taken.some((t) => sameSpace(t, s)));
}

/** Gets the instance of a card dropped on an element. The latest handler is used, and it stays attached. */
export function useCardDrop<T extends HTMLElement>(ref: RefObject<T | null>, onDrop: (instance: number) => void) {
  const latest = useRef(onDrop);
  latest.current = onDrop;
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const drop = (ev: Event) => {
      ev.stopPropagation();
      latest.current(Number((ev as CustomEvent<number>).detail));
    };
    el.addEventListener("cf-card-drop", drop);
    return () => el.removeEventListener("cf-card-drop", drop);
  }, [ref]);
}

function SpaceBox({ label, open, onDrop, children }: { label: string; open: boolean; onDrop: (instance: number) => void; children?: ReactNode }) {
  const ref = useRef<HTMLDivElement>(null);
  useCardDrop(ref, onDrop);
  return (
    <div ref={ref} role="group" aria-label={label} className={`board-space${open ? " open" : ""}${children ? " taken" : ""}`} data-drop-zone={`space:${label}`}>
      {children}
    </div>
  );
}

/**
 * The cards of a zone on their spaces. `renderCard` draws one card;
 * `dragging` is a card held over the table and `onDrop` puts it on a space.
 * Attached cards lie under the card they are on, and cards without a space
 * (types that don't stand on the board, or when it is full) go below.
 */
export function BoardCards({
  view,
  z,
  seat,
  renderCard,
  dragging = null,
  onDrop,
  playerName,
}: {
  view: MatchView;
  z: MatchZoneView;
  seat: number;
  renderCard: (c: MatchCardView) => ReactNode;
  dragging?: MatchCardView | null;
  onDrop?: (instance: number, space: BoardSpace) => void;
  playerName: (p: number) => string;
}) {
  const b = view.board!;
  const cards = z.cards ?? [];
  const placed = cards.filter((c) => c.place);
  const hosts = new Set(placed.map((c) => c.instance));
  const under = (c: MatchCardView) => cards.filter((x) => x.attachedTo === c.instance);
  const rest = cards.filter((c) => !c.place && !(c.attachedTo !== null && hosts.has(c.attachedTo)));
  const rows = spaceRows(b, seat, z.owner);
  const open = dragging && onDrop ? playSpaces(view, dragging) : [];
  const near = z.owner === seat || b.layout === "grid";
  const names = b.layout === "lanes" && (
    <div className="board-lane-names" aria-hidden={!near || undefined}>
      {b.names.map((n, i) => (
        <span key={i}>{n}</span>
      ))}
    </div>
  );
  return (
    <div className={`board board-${b.layout}`} style={{ ["--board-columns" as string]: rows[0]?.length ?? 1, ["--board-rows" as string]: rows.length } as CSSProperties}>
      {near && names}
      <div className="board-spaces">
        {rows.flat().map((s) => {
          const card = placed.find((c) => sameSpace(c.place, s));
          return (
            <SpaceBox key={`${s.column}-${s.row}`} label={spaceWords(b, s, playerName)} open={open.some((o) => sameSpace(o, s))} onDrop={(instance) => onDrop?.(instance, s)}>
              {card && (
                <ul className="plain-list board-stack">
                  {renderCard(card)}
                  {under(card).map(renderCard)}
                </ul>
              )}
            </SpaceBox>
          );
        })}
      </div>
      {!near && names}
      {rest.length > 0 && <ul className="table-cards row board-rest">{rest.map(renderCard)}</ul>}
    </div>
  );
}

/** Picking a space: a small board whose free spaces are buttons. */
export function SpacePicker({ view, choice, onPick, playerName }: { view: MatchView; choice: MatchChoiceView; onPick: (index: number) => void; playerName: (p: number) => string }) {
  const b = view.board;
  const spaces = choice.spaces ?? [];
  if (!b) return null;
  const cards = view.zones.flatMap((z) => z.cards ?? []);
  const at = (s: BoardSpace) => cards.find((c) => sameSpace(c.place, s));
  const others = view.players.map((p) => p.index).filter((p) => p !== choice.player);
  const sides: (number | null)[] = b.layout === "lanes" ? [...others, choice.player] : [null];
  const used = sides.filter((side) => side === null || spaces.some((s) => s?.side === side) || side === choice.player);
  return (
    <div className="space-picker">
      {used.map((side) => {
        const rows = spaceRows(b, choice.player, side);
        return (
          <div key={side ?? "grid"} className="stack tight">
            {used.length > 1 && side !== null && <span className="small muted">{playerName(side)}</span>}
            <div className="board-spaces" style={{ ["--board-columns" as string]: rows[0].length } as CSSProperties}>
              {rows.flat().map((s) => {
                const i = spaces.findIndex((x) => sameSpace(x, s));
                const c = at(s);
                const what = c ? c.name || "Face-down card" : "";
                return (
                  <button key={`${s.column}-${s.row}`} type="button" disabled={i < 0} className={i < 0 ? undefined : "open"} aria-label={`${spaceWords(b, s, playerName)}${what ? `: ${what}` : ""}`} onClick={() => onPick(i)}>
                    {what || (b.layout === "lanes" ? b.names[s.column] : "")}
                  </button>
                );
              })}
            </div>
          </div>
        );
      })}
      {spaces.map((s, i) => {
        const o = choice.options[i];
        return s === null && o?.type === "label" ? (
          <button key={i} type="button" onClick={() => onPick(i)}>
            {o.label}
          </button>
        ) : null;
      })}
    </div>
  );
}

/** "Space" in the card details: where the card goes when it is played. */
export function SpaceSelect({ view, card, value, onChange }: { view: MatchView; card: MatchCardView; value: BoardSpace | null; onChange: (s: BoardSpace | null) => void }) {
  const b = view.board;
  const spaces = playSpaces(view, card);
  if (!b || spaces.length === 0) return null;
  const i = spaces.findIndex((s) => sameSpace(s, value));
  return (
    <label>
      Space
      <select aria-label="Play to space" value={i < 0 ? "" : String(i)} onChange={(e) => onChange(e.target.value === "" ? null : spaces[Number(e.target.value)])}>
        <option value="">The first free one</option>
        {spaces.map((s, k) => (
          <option key={k} value={k}>
            {spaceWords(b, s)}
          </option>
        ))}
      </select>
    </label>
  );
}
