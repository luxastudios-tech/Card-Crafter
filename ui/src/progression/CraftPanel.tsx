// Crafting for one card, under its enlarged picture: make a copy, or break
// spare copies down. Used by the Packs screen (Player and pack test).
import { useState } from "react";
import { errorMessage } from "../api/client";
import type { Card, FoilKind } from "../api/types";
import { amount } from "../packs/ShopSettings";
import { livePrints, printName } from "../render/versions";
import type { CraftAction, CraftOutcome, CraftStatus } from "./types";

export function CraftPanel({ card, craft, foils, run }: { card: Card; craft: CraftStatus; foils: FoilKind[]; run: (a: CraftAction) => Promise<CraftOutcome> }) {
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState<{ bad: boolean; text: string } | null>(null);
  const o = craft.cards.find((c) => c.cardId === card.id);
  if (!o) return null;
  const text = (n: number) => amount(n, craft.name, craft.icon);
  const go = async (a: CraftAction, said: (r: CraftOutcome) => string) => {
    setBusy(true);
    setNote(null);
    try {
      const r = await run(a);
      setNote({ bad: false, text: said(r) });
    } catch (e) {
      setNote({ bad: true, text: errorMessage(e) });
    } finally {
      setBusy(false);
    }
  };
  const down = (n: number, foil?: string) => go({ type: "breakDown", items: [{ cardId: card.id, ...(foil ? { foil } : {}), count: n }] }, (r) => `You got ${text(r.gained)}.`);
  const foilRows = livePrints(card, o.spareFoils, foils);
  const none = !o.makeable && o.spare === 0 && foilRows.length === 0;
  return (
    <div className="craft-panel stack tight" role="group" aria-label={`Craft ${card.name}`}>
      <span className="small">You have {text(craft.dust)}</span>
      <div className="row wrap">
        {o.makeable && o.costs !== null && (
          <button type="button" className="primary" disabled={busy || craft.dust < o.costs} title={craft.dust < o.costs ? `You need ${text(o.costs - craft.dust)} more` : undefined} onClick={() => void go({ type: "make", cardId: card.id }, () => `You made ${card.name}.`)}>
            Make for {text(o.costs)}
          </button>
        )}
        {o.gives !== null && o.spare > 0 && (
          <button type="button" disabled={busy} onClick={() => void down(1)}>
            Break down 1 for {text(o.gives)}
          </button>
        )}
        {o.gives !== null && o.spare > 1 && (
          <button type="button" disabled={busy} onClick={() => void down(o.spare)}>
            Break down {o.spare} for {text(o.gives * o.spare)}
          </button>
        )}
        {foilRows.map(([k, n]) => (
          <button key={k} type="button" disabled={busy} onClick={() => void down(1, k)}>
            Break down 1 {printName(card, k, foils)} for {text(o.foilGives ?? 0)}
            {n > 1 ? ` (${n} spare)` : ""}
          </button>
        ))}
      </div>
      {none && <span className="small muted">{o.costs === null && o.gives === null ? "This card cannot be crafted." : "Nothing to make or break down here."}</span>}
      {note && (
        <span className={note.bad ? "small danger-text" : "small"} role="status">
          {note.text}
        </span>
      )}
    </div>
  );
}
