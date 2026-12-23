// How the copies of one card in a deck look: how many are which version or
// foil. Copies not given one are plain. Used by the studio's Deck Builder and
// the Player's decks.
import { useState } from "react";
import type { Card, FoilKind, PrintCounts, SetupSnapshot } from "../api/types";
import type { CardHoverHandlers } from "./CardHover";
import { CardFace } from "../render/CardFace";
import { printLook, printName } from "../render/versions";

export function PrintPicker({
  card,
  snap,
  foils,
  count,
  options,
  value,
  automatic,
  onChange,
  onAutomatic,
  hover,
}: {
  card: Card;
  snap: SetupSnapshot;
  foils: FoilKind[];
  /** Copies in the deck. */
  count: number;
  /** Prints to choose from, with how many of each can be used (Infinity: any number). */
  options: { print: string; max: number }[];
  value: PrintCounts;
  /** The look was chosen automatically (Player decks). */
  automatic?: boolean;
  onChange: (v: PrintCounts) => void;
  /** Go back to choosing automatically; missing: not offered. */
  onAutomatic?: () => void;
  /** Enlarge a look while the pointer rests on it. */
  hover?: (card: Card | undefined, foil?: FoilKind) => CardHoverHandlers;
}) {
  const [open, setOpen] = useState(false);
  const rows = options.map((o) => ({ ...o, name: printName(card, o.print, foils), n: Math.min(value[o.print] ?? 0, count) })).filter((o): o is typeof o & { name: string } => o.name !== null);
  if (rows.length === 0 || count === 0) return null;
  const special = rows.reduce((n, r) => n + r.n, 0);
  const plain = Math.max(0, count - special);
  const set = (print: string, n: number) => {
    const next: PrintCounts = {};
    for (const r of rows) {
      const m = r.print === print ? n : r.n;
      if (m > 0) next[r.print] = m;
    }
    onChange(next);
  };
  const parts = [...rows.filter((r) => r.n > 0).map((r) => `${r.n} ${r.name}`), ...(plain > 0 && special > 0 ? [`${plain} normal`] : [])];
  return (
    <div className="print-picker">
      <button type="button" className="link small" aria-expanded={open} aria-label={`Versions and foils of ${card.name}`} onClick={() => setOpen(!open)}>
        {parts.length ? parts.join(", ") : "Normal copies"}
        {automatic ? " (automatic)" : ""}
      </button>
      {open && (
        <ul className="print-picker-rows" aria-label={`Copies of ${card.name} by look`}>
          <li {...hover?.(card)}>
            <span className="print-thumb">
              <CardFace card={card} snap={snap} width={44} />
            </span>
            <span className="grow">Normal</span>
            <span aria-label="Normal copies">{plain}</span>
          </li>
          {rows.map((r) => {
            const look = printLook(card, r.print, foils);
            return (
              <li key={r.print} {...hover?.(look.card, look.foil)}>
                <span className="print-thumb">
                  <CardFace card={look.card} snap={snap} width={44} foil={look.foil} />
                </span>
                <span className="grow">
                  {r.name}
                  {Number.isFinite(r.max) && <span className="muted small"> (you own {r.max})</span>}
                </span>
                <button type="button" aria-label={`One ${r.name} less`} disabled={r.n === 0} onClick={() => set(r.print, r.n - 1)}>
                  −
                </button>
                <span aria-label={`${r.name} copies`}>{r.n}</span>
                <button type="button" aria-label={`One ${r.name} more`} disabled={plain === 0 || r.n >= r.max} onClick={() => set(r.print, r.n + 1)}>
                  +
                </button>
              </li>
            );
          })}
          {onAutomatic && !automatic && (
            <li>
              <button type="button" className="link small" onClick={onAutomatic}>
                Choose automatically
              </button>
            </li>
          )}
        </ul>
      )}
    </div>
  );
}
