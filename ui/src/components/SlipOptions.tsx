// The low-ink part of the print dialog: which cards get a plain text slip,
// and which of them changed since they were last printed.
import { useEffect, useMemo, useState } from "react";
import { api, errorMessage } from "../api/client";
import { looksApi } from "../api/looks";
import type { Card, DeckEntry, LibraryEffect, SetupSnapshot } from "../api/types";
import type { SheetItem } from "../render/printSheet";
import { slipFor, slipMark, slipSvg, type Slip, type SlipMark } from "../render/slips";

export interface SlipChoice {
  /** The deck's cards with their copies, or every card of the project once. */
  cards: "deck" | "all";
  only: "changed" | "every";
}

export interface SlipPlan {
  ready: boolean;
  error: string | null;
  items: SheetItem[];
  /** Different cards among them, by whether they are new, changed or the same. */
  counts: { new: number; changed: number; same: number };
  /** Card id -> fingerprint, to remember once the sheets are written. */
  prints: Record<string, string>;
}

/** What to print for a choice; reads what was printed before once `active`. */
export function useSlips(active: boolean, choice: SlipChoice, entries: DeckEntry[], leaderId: string | null | undefined, cards: Map<string, Card>, snap: SetupSnapshot): SlipPlan {
  const [known, setKnown] = useState<{ printed: Record<string, string>; library: LibraryEffect[] } | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    if (!active || known) return;
    let off = false;
    Promise.all([looksApi.printedSlips(), api.effectLibrary()])
      .then(([printed, library]) => !off && setKnown({ printed, library }))
      .catch((e) => !off && setError(errorMessage(e)));
    return () => {
      off = true;
    };
  }, [active, known]);
  return useMemo(() => {
    const plan: SlipPlan = { ready: !!known, error, items: [], counts: { new: 0, changed: 0, same: 0 }, prints: {} };
    if (!active || !known) return plan;
    const wanted: [Card, number][] = [];
    if (choice.cards === "all") {
      for (const c of [...cards.values()].filter((x) => !x.deletedAt).sort((a, b) => a.name.localeCompare(b.name))) wanted.push([c, 1]);
    } else {
      const counts = new Map<string, number>();
      if (leaderId) counts.set(leaderId, 1);
      for (const e of entries) counts.set(e.cardId, (counts.get(e.cardId) ?? 0) + e.count);
      for (const [id, n] of counts) if (cards.has(id)) wanted.push([cards.get(id)!, n]);
    }
    // On the first print everything is new: marking it all would say nothing.
    const first = Object.keys(known.printed).length === 0;
    for (const [card, copies] of wanted) {
      const slip: Slip = slipFor(card, snap, known.library);
      const mark: SlipMark = slipMark(slip, known.printed);
      plan.counts[mark ?? "same"]++;
      if (choice.only === "changed" && !mark) continue;
      plan.prints[card.id] = slip.print;
      for (let i = 0; i < copies; i++) plan.items.push({ key: card.id, width: slip.width, height: slip.height, svg: () => slipSvg(slip, first ? null : mark, snap) });
    }
    return plan;
  }, [active, known, error, choice.cards, choice.only, entries, leaderId, cards, snap]);
}

export function SlipOptions({ value, onChange, plan, disabled }: { value: SlipChoice; onChange: (v: SlipChoice) => void; plan: SlipPlan; disabled: boolean }) {
  const n = plan.counts;
  return (
    <>
      <p className="muted small">
        Plain black text at card size, without artwork or color, to slide into a sleeve in front of another card. New and changed cards are marked, and Homebrew remembers what you printed, so next time you can print only what
        changed.
      </p>
      <label>
        Cards
        <select value={value.cards} disabled={disabled} onChange={(e) => onChange({ ...value, cards: e.target.value as "deck" })}>
          <option value="deck">This deck, every copy</option>
          <option value="all">Every card in the project, one each</option>
        </select>
      </label>
      <label>
        Print
        <select value={value.only} disabled={disabled} onChange={(e) => onChange({ ...value, only: e.target.value as "changed" })}>
          <option value="changed">Only new and changed cards</option>
          <option value="every">All of them</option>
        </select>
      </label>
      {plan.ready && (
        <p className="small" aria-label="Changes">
          {n.new} new, {n.changed} changed, {n.same} the same as last printed.
        </p>
      )}
      {plan.error && <p className="danger-text">{plan.error}</p>}
    </>
  );
}
