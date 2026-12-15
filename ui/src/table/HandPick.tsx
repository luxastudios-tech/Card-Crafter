// Picking cards from another player's hand: the cards are shown fanned out
// face down in the middle of the screen, and the chooser clicks the ones
// they want, like drawing from a hand held out to them. A target set to
// "random" never asks: the match picks by itself.

import type { ReactNode } from "react";
import type { MatchView, OptionView } from "../api/types";
import { handSlot } from "./battle";

type CardOption = Extract<OptionView, { type: "card" }>;

/** The choice's options that are hidden cards in another player's hand. */
export function hiddenHandOptions(view: MatchView): CardOption[] {
  const choice = view.choice;
  if (!choice) return [];
  return choice.options.filter((o): o is CardOption => {
    if (o.type !== "card" || !o.zone || o.zone.owner === null || o.zone.owner === choice.player) return false;
    const zone = view.zones.find((z) => z.zone === o.zone!.zone && z.owner === o.zone!.owner);
    return zone?.role === "hand";
  });
}

export function HandPickFan({
  view,
  options,
  picked,
  onToggle,
  onConfirm,
  canConfirm,
  cardBack,
  ownerName,
}: {
  view: MatchView;
  options: CardOption[];
  picked: Set<number>;
  onToggle: (o: CardOption) => void;
  onConfirm: () => void;
  canConfirm: boolean;
  cardBack?: ReactNode;
  ownerName: (p: number) => string;
}) {
  const choice = view.choice!;
  const owners = [...new Set(options.map((o) => o.zone!.owner!))];
  const whose = owners.map(ownerName).join(" and ");
  const n = options.length;
  const want = choice.min === choice.max ? `${choice.min}` : `${choice.min} to ${choice.max}`;
  return (
    <div className="hand-pick" role="dialog" aria-label={`Pick from ${whose}'s hand`}>
      <div className="hand-pick-box">
        <strong>{choice.prompt}</strong>
        <span className="muted small">
          Pick {want} from {whose}'s hand. You can't see which cards they are.
        </span>
        <ul className="hand-pick-fan" style={{ ["--n" as string]: n }}>
          {options.map((o, i) => {
            const s = handSlot(i, n, Math.min(60, 8 * n));
            const on = picked.has(o.instance);
            return (
              <li key={o.instance} style={{ ["--rot" as string]: `${s.rotate}deg`, ["--drop" as string]: `${s.drop}%`, zIndex: i + 1 }}>
                <button type="button" className={`hand-pick-card${on ? " picked" : ""}`} aria-pressed={on} aria-label={`Card ${i + 1} of ${n} in ${whose}'s hand`} onClick={() => onToggle(o)}>
                  {cardBack ?? <span className="hand-pick-back" />}
                </button>
              </li>
            );
          })}
        </ul>
        <div className="row">
          <button type="button" className="primary" disabled={!canConfirm} onClick={onConfirm}>
            Take {choice.max === 1 ? "this card" : "these cards"}
          </button>
        </div>
      </div>
    </div>
  );
}
