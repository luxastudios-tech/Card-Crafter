import { useEffect, useState } from "react";
import { kitsApi, type StarterKit } from "./kits";

const plural = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;

/** Choose a starter kit for a new project, and read how its game is played. */
export function KitPicker({ value, onChange, whole, onWhole }: { value: string; onChange: (id: string) => void; /** Set up a whole game around the kit. */ whole: boolean; onWhole: (on: boolean) => void }) {
  const [kits, setKits] = useState<StarterKit[]>([]);
  useEffect(() => {
    let live = true;
    kitsApi.list().then(
      (l) => live && setKits(l ?? []),
      // A new project can still start with the demo or empty.
      () => {},
    );
    return () => {
      live = false;
    };
  }, []);
  if (!kits.length) return null;
  const kit = kits.find((k) => k.id === value);
  return (
    <>
      <label>
        Start from a small working game
        <select value={value} onChange={(e) => onChange(e.target.value)}>
          <option value="">No, thanks</option>
          {kits.map((k) => (
            <option key={k.id} value={k.id}>
              {k.name}
            </option>
          ))}
        </select>
      </label>
      {kit && (
        <div className="panel stack kit-about">
          <p>{kit.summary}</p>
          <details>
            <summary>How it is played</summary>
            <ul>
              {kit.howToPlay.map((line) => (
                <li key={line}>{line}</li>
              ))}
            </ul>
          </details>
          <p className="muted small">
            {plural(kit.cards, "card")}, {plural(kit.decks, "ready deck")} and {plural(kit.opponents, "computer opponent")}. Everything in it is yours to change. {kit.changeFirst}
          </p>
          {kit.wholeGame && (
            <label className="check">
              <input type="checkbox" checked={whole} onChange={(e) => onWhole(e.target.checked)} />
              Set up a whole game around it (card packs, a shop, a campaign, rewards and events)
            </label>
          )}
        </div>
      )}
    </>
  );
}
