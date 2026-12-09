// The card editor's Effects tab: which visual effects this card plays when
// it is played, destroyed, for each of its abilities, and for each action.
// Anything left on "Default" uses the card type's choice.
import { useState } from "react";
import type { Ability, CardTypeData, CardVisuals, SetupItem, SetupSnapshot, VisualSlot } from "../api/types";
import { effectsOfKind, useEffectLibrary } from "../effects/library";
import { SlotPicker } from "./components";
import { cleanSlots, slotLabel } from "./resolve";

interface Props {
  snap: SetupSnapshot;
  type: SetupItem<CardTypeData> | undefined;
  values: Record<string, unknown>;
  value: CardVisuals | undefined;
  onChange: (v: CardVisuals | undefined) => void;
  disabled?: boolean;
  onOpenSetup?: () => void;
}

/** The card's own abilities, from its Abilities fields. */
export function cardAbilities(type: SetupItem<CardTypeData> | undefined, values: Record<string, unknown>): Ability[] {
  return (type?.data.fields ?? []).filter((f) => f.kind === "abilities").flatMap((f) => (Array.isArray(values[f.id]) ? (values[f.id] as Ability[]) : []));
}

const inheritedName = (snap: SetupSnapshot, s: VisualSlot | undefined): string | null => {
  const l = slotLabel(snap, s);
  return l === "Nothing" || l === "No effect" ? null : l;
};

export function CardEffectsTab({ snap, type, values, value, onChange, disabled }: Props) {
  const v = value ?? {};
  const tv = type?.data.visuals ?? {};
  const lib = useEffectLibrary();
  const actions = effectsOfKind(lib.effects, "action");
  const [adding, setAdding] = useState("");
  const set = (patch: Partial<CardVisuals>) => onChange(cleanSlots({ ...v, ...patch } as Record<string, unknown>) as CardVisuals | undefined);
  const setMap = (key: "abilities" | "actions", id: string, s: VisualSlot | undefined) => {
    const next = { ...(v[key] ?? {}) };
    if (s) next[id] = s;
    else delete next[id];
    set({ [key]: next });
  };
  const abilities = cardAbilities(type, values);
  // Actions this card's abilities use, plus any the card already overrides.
  const used = new Set<string>();
  const walk = (steps: unknown[]) => {
    for (const st of steps as { do?: string; effect?: string; then?: unknown[]; otherwise?: unknown[]; steps?: unknown[]; heads?: unknown[]; tails?: unknown[]; options?: { steps: unknown[] }[] }[]) {
      if (st.do === "effect" && st.effect) used.add(st.effect);
      [st.then, st.otherwise, st.steps, st.heads, st.tails].forEach((x) => Array.isArray(x) && walk(x));
      st.options?.forEach((o) => walk(o.steps ?? []));
    }
  };
  abilities.forEach((a) => walk(a.steps ?? []));
  Object.keys(v.actions ?? {}).forEach((k) => used.add(k));
  const actionName = (id: string) => actions.find((a) => a.id === id)?.name ?? id;
  const actionDefault = (id: string) => inheritedName(snap, tv.actions?.[id] ?? tv.action);

  return (
    <div className="stack">
      <p className="muted small">
        Animations the game table plays for this card. &quot;Default&quot; uses what {type?.name ?? "its card type"} sets in Game setup. Make new effects in
        Game setup, Visual effects.
      </p>
      {snap.visualEffects.length === 0 && <p className="muted small">No visual effects yet. Add some in Game setup, Visual effects.</p>}
      <fieldset>
        <legend>This card</legend>
        <SlotPicker label="When it is played" value={v.played} snap={snap} inherited={inheritedName(snap, tv.played)} disabled={disabled} onChange={(played) => set({ played })} />
        <SlotPicker label="When it is destroyed" value={v.destroyed} snap={snap} inherited={inheritedName(snap, tv.destroyed)} disabled={disabled} onChange={(destroyed) => set({ destroyed })} />
      </fieldset>
      <fieldset>
        <legend>Its abilities</legend>
        <p className="muted small">
          An effect set here plays once when the ability is used, from this card to everything it affects, in place of the effects for its actions.
          &quot;No effect&quot; plays nothing for it.
        </p>
        {abilities.length === 0 && <p className="muted small">This card has no abilities of its own. Add them in Card configuration.</p>}
        {abilities.map((a, i) => (
          <SlotPicker
            key={a.id || i}
            label={`When ${a.name || `ability ${i + 1}`} is used`}
            value={v.abilities?.[a.id]}
            snap={snap}
            inherited={null}
            disabled={disabled || !a.id}
            onChange={(s) => setMap("abilities", a.id, s)}
          />
        ))}
      </fieldset>
      <fieldset>
        <legend>Its actions</legend>
        <p className="muted small">Change the effect for one action (such as Damage) on this card only. It plays for each use, from this card to what the action affects.</p>
        {used.size === 0 && <p className="muted small">This card&apos;s abilities use no actions.</p>}
        {[...used].map((id) => (
          <SlotPicker key={id} label={`When it uses ${actionName(id)}`} value={v.actions?.[id]} snap={snap} inherited={actionDefault(id)} disabled={disabled} onChange={(s) => setMap("actions", id, s)} />
        ))}
        <div className="row">
          <select aria-label="Another action" value={adding} disabled={disabled || actions.length === 0} onChange={(e) => setAdding(e.target.value)}>
            <option value="">Another action…</option>
            {actions
              .filter((a) => !used.has(a.id))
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
              setMap("actions", adding, { effect: snap.visualEffects[0].id });
              setAdding("");
            }}
          >
            Add
          </button>
        </div>
      </fieldset>
    </div>
  );
}
