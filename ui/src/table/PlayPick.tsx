// Picks asked for when a card is dragged onto the table but cannot simply be
// played: the card it goes on top of, the cards given up to pay for it, and
// the materials it gives up. The engine's actions list says which picks a
// card needs and which cards may be picked, so this panel only offers
// choices the match accepts.

import { useState } from "react";
import type { MatchCardView, MatchCommand, MatchView } from "../api/types";
import type { PlayAsk } from "./TableRenderer";
import { cardName } from "../routes/TestBench";

export function PlayPick({ ask, view, act, onClose }: { ask: PlayAsk; view: MatchView; act: (cmd: MatchCommand, player?: number) => void; onClose: () => void }) {
  const all = view.zones.flatMap((z) => (z.cards ?? []).map((c) => ({ c, role: z.role })));
  const byId = new Map<number, MatchCardView>(all.map(({ c }) => [c.instance, c]));
  const played = byId.get(ask.instance);
  // Materials: the player's own cards outside their deck (the match checks
  // the requirement's filter and says why a pick does not fit).
  const materialCards = ask.materials ? all.filter(({ c, role }) => role !== "deck" && c.controller === ask.controller && c.instance !== ask.instance && !c.hidden).map(({ c }) => c) : [];
  const [onto, setOnto] = useState<number | null>(ask.onto.length === 1 ? ask.onto[0] : null);
  const [payment, setPayment] = useState<number[]>([]);
  const [materials, setMaterials] = useState<number[]>([]);
  const label = (i: number) => {
    const c = byId.get(i);
    return c ? `${cardName(c)} (#${i})` : `Card #${i}`;
  };
  const toggle = (list: number[], set: (v: number[]) => void, i: number) => set(list.includes(i) ? list.filter((x) => x !== i) : [...list, i]);
  const ready = (ask.onto.length === 0 || onto !== null) && (ask.payWith.length === 0 || payment.length > 0);
  const play = () => {
    const cmd: MatchCommand = {
      type: "playCard",
      instance: ask.instance,
      zone: ask.zone,
      onto,
      payment,
      ...(materials.length ? { materials } : {}),
      ...(ask.x !== null ? { x: ask.x } : {}),
      ...(ask.space && onto === null ? { space: ask.space } : {}),
    };
    act(cmd, ask.controller);
    onClose();
  };
  const name = played ? cardName(played) : "this card";
  return (
    <div className="hand-pick" role="dialog" aria-modal="true" aria-label={`Play ${name}`}>
      <div className="hand-pick-box play-pick">
        <strong>Play {name}</strong>
        {ask.onto.length > 0 && (
          <fieldset>
            <legend className="small">Put it on top of</legend>
            {ask.onto.map((i) => (
              <label key={i} className="check">
                <input type="radio" name="play-onto" checked={onto === i} onChange={() => setOnto(i)} />
                {label(i)}
              </label>
            ))}
          </fieldset>
        )}
        {ask.payWith.length > 0 && (
          <fieldset>
            <legend className="small">Give up to pay for it</legend>
            {ask.payWith.map((i) => (
              <label key={i} className="check">
                <input type="checkbox" aria-label={`Pay with ${label(i)}`} checked={payment.includes(i)} onChange={() => toggle(payment, setPayment, i)} />
                {label(i)}
              </label>
            ))}
          </fieldset>
        )}
        {materialCards.length > 0 && (
          <fieldset>
            <legend className="small">Materials ({materials.length ? `${materials.length} picked` : "none picked: the match picks the first that fit"})</legend>
            {materialCards.map((c) => (
              <label key={c.instance} className="check">
                <input type="checkbox" aria-label={`Use ${label(c.instance)} as a material`} checked={materials.includes(c.instance)} onChange={() => toggle(materials, setMaterials, c.instance)} />
                {label(c.instance)}
              </label>
            ))}
          </fieldset>
        )}
        <div className="row">
          <button type="button" className="primary" disabled={!ready} onClick={play}>
            Play
          </button>
          <button type="button" onClick={onClose}>
            Cancel
          </button>
        </div>
      </div>
    </div>
  );
}
