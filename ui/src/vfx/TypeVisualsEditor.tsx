// A card type's default visual effects: when a card is played, when it is
// destroyed, and for each action its abilities run.
import { useState } from "react";
import type { SetupSnapshot, TypeVisuals, VisualSlot } from "../api/types";
import { effectsOfKind, useEffectLibrary } from "../effects/library";
import { SlotPicker } from "./components";
import { cleanSlots } from "./resolve";

export function TypeVisualsEditor({ value, onChange, snap, disabled }: { value: TypeVisuals | undefined; onChange: (v: TypeVisuals | undefined) => void; snap: SetupSnapshot; disabled?: boolean }) {
  const v = value ?? {};
  const lib = useEffectLibrary();
  const [adding, setAdding] = useState("");
  const actions = effectsOfKind(lib.effects, "action");
  const set = (patch: Partial<TypeVisuals>) => onChange(cleanSlots({ ...v, ...patch } as Record<string, unknown>) as TypeVisuals | undefined);
  const setAction = (id: string, s: VisualSlot | undefined) => {
    const next = { ...(v.actions ?? {}) };
    if (s) next[id] = s;
    else delete next[id];
    set({ actions: next });
  };
  const listed = Object.keys(v.actions ?? {});
  const nameOf = (id: string) => actions.find((a) => a.id === id)?.name ?? id;
  return (
    <fieldset>
      <legend>Visual effects</legend>
      <p className="muted small">
        Animations every card of this type plays on the game table. Make the effects themselves in the Visual effects tab. Each card can change these in
        its Effects tab.
      </p>
      {snap.visualEffects.length === 0 && <p className="muted small">No visual effects yet. Add some in the Visual effects tab first.</p>}
      <SlotPicker label="When a card is played" value={v.played} snap={snap} disabled={disabled} onChange={(played) => set({ played })} />
      <SlotPicker label="When a card is destroyed" value={v.destroyed} snap={snap} disabled={disabled} onChange={(destroyed) => set({ destroyed })} />
      <SlotPicker label="When an ability runs any other action" value={v.action} snap={snap} disabled={disabled} onChange={(action) => set({ action })} />
      <p className="small">Card actions</p>
      <p className="muted small">Pick an effect for each action, such as a slash for Damage or sparkles for Heal. It flies or plays from the card to each thing the action affects.</p>
      {listed.length === 0 && <p className="muted small">No actions set.</p>}
      {listed.map((id) => (
        <div key={id} className="row">
          <SlotPicker label={`When an ability uses ${nameOf(id)}`} value={v.actions?.[id]} snap={snap} disabled={disabled} onChange={(s) => setAction(id, s ?? { off: true })} />
          <button type="button" className="link danger-text" disabled={disabled} aria-label={`Remove ${nameOf(id)}`} onClick={() => setAction(id, undefined)}>
            Remove
          </button>
        </div>
      ))}
      <div className="row">
        <select aria-label="Add a card action" value={adding} disabled={disabled || actions.length === 0} onChange={(e) => setAdding(e.target.value)}>
          <option value="">{lib.loading ? "Loading actions…" : "Choose an action…"}</option>
          {actions
            .filter((a) => !listed.includes(a.id))
            .map((a) => (
              <option key={a.id} value={a.id}>
                {a.name}
              </option>
            ))}
        </select>
        <button
          type="button"
          disabled={disabled || !adding || snap.visualEffects.length === 0}
          onClick={() => {
            setAction(adding, { effect: snap.visualEffects[0].id });
            setAdding("");
          }}
        >
          Add action
        </button>
      </div>
    </fieldset>
  );
}
