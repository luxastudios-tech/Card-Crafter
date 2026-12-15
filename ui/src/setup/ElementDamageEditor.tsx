import type { ElementDamage, SetupSnapshot } from "../api/types";
import { NumberInput } from "./controls";

/** Rules > what element interaction labels do to damage. */
export function ElementDamageEditor({ value, onChange, snap, disabled }: { value: ElementDamage[]; onChange: (v: ElementDamage[]) => void; snap: SetupSnapshot; disabled?: boolean }) {
  // Labels creators already use in element interactions, offered first.
  const labels = [...new Set(snap.elements.flatMap((e) => Object.values(e.data.relations ?? {}) as string[]))].filter(Boolean).sort();
  const setAt = (i: number, patch: Partial<ElementDamage>) => onChange(value.map((x, j) => (j === i ? { ...x, ...patch } : x)));
  return (
    <fieldset>
      <legend>Element interactions in damage</legend>
      <p className="muted small">
        When a card&apos;s ability damages a card, each interaction label between the source&apos;s elements and the damaged card&apos;s elements changes the damage: weakness, resistance, immunity. Set the labels on each element&apos;s interactions.
      </p>
      <datalist id="element-labels">
        {labels.map((l) => (
          <option key={l} value={l} />
        ))}
      </datalist>
      {value.map((d, i) => (
        <div className="row wrap" key={i}>
          <label>
            When the label is
            <input className="narrow" list="element-labels" value={d.label} maxLength={24} disabled={disabled} onChange={(e) => setAt(i, { label: e.target.value })} />
          </label>
          <label>
            the damage
            <select aria-label="Damage change" value={d.change} disabled={disabled} onChange={(e) => setAt(i, { change: e.target.value as ElementDamage["change"], amount: e.target.value === "multiply" ? 200 : e.target.value === "prevent" ? 0 : 1 })}>
              <option value="multiply">is multiplied by a percent</option>
              <option value="add">goes up by</option>
              <option value="subtract">goes down by</option>
              <option value="prevent">is prevented</option>
            </select>
          </label>
          {d.change !== "prevent" && (
            <NumberInput label={d.change === "multiply" ? "Percent" : "Amount"} value={d.amount} min={0} max={1000} disabled={disabled} onChange={(n) => setAt(i, { amount: Math.max(0, Math.min(1000, n ?? 0)) })} />
          )}
          <button type="button" className="link danger-text" disabled={disabled} onClick={() => onChange(value.filter((_, j) => j !== i))}>
            Remove
          </button>
        </div>
      ))}
      <div>
        <button type="button" disabled={disabled || value.length >= 20} onClick={() => onChange([...value, { label: labels[0] ?? "weak", change: "multiply", amount: 200 }])}>
          Add a label rule
        </button>
      </div>
    </fieldset>
  );
}
