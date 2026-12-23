// The studio's crafting settings: the material, and what each rarity gives
// and costs.
import type { SetupSnapshot } from "../api/types";
import { MAX_PRICE } from "../packs/ShopSettings";
import { Check, NumberInput } from "../setup/controls";
import { DEFAULT_CRAFTING, suggestedValues, tidyCrafting } from "./model";
import type { CraftRules, CraftValue } from "./types";

const clamp = (v: number | null, max: number) => Math.max(0, Math.min(max, Math.round(v ?? 0)));

function ValueRow({ name, value, onChange, disabled }: { name: string; value: CraftValue; onChange: (v: CraftValue) => void; disabled?: boolean }) {
  const set = (key: "gives" | "costs", v: number | undefined) => {
    const next = { ...value };
    if (v === undefined) delete next[key];
    else next[key] = v;
    onChange(next);
  };
  const cell = (key: "gives" | "costs", on: string, label: string, start: number) => (
    <td>
      <div className="row">
        <input type="checkbox" aria-label={on} checked={value[key] !== undefined} disabled={disabled} onChange={(e) => set(key, e.target.checked ? start : undefined)} />
        {value[key] !== undefined ? (
          <input type="number" className="narrow" aria-label={label} value={value[key]} min={0} max={MAX_PRICE} disabled={disabled} onChange={(e) => set(key, clamp(Number(e.target.value), MAX_PRICE))} />
        ) : (
          <span className="small muted">Not possible</span>
        )}
      </div>
    </td>
  );
  const loop = value.gives !== undefined && value.costs !== undefined && value.gives > value.costs;
  return (
    <tr>
      <th scope="row">
        {name}
        {loop && <p className="small danger-text">Breaking down gives more than making costs.</p>}
      </th>
      {cell("gives", `Break down ${name}`, `${name} gives`, 5)}
      {cell("costs", `Make ${name}`, `${name} costs`, 40)}
    </tr>
  );
}

export function CraftSettings({ value, snap, copies, onChange, disabled }: { value: CraftRules | undefined; snap: SetupSnapshot; /** The collection counts copies. */ copies: boolean; onChange: (c: CraftRules) => void; disabled?: boolean }) {
  const c = value ?? DEFAULT_CRAFTING;
  const fresh = !tidyCrafting({ ...c, enabled: false });
  return (
    <div className="stack" role="group" aria-label="Crafting">
      <Check
        label="Players can craft cards"
        checked={c.enabled}
        disabled={disabled}
        onChange={(enabled) => onChange(enabled && fresh ? { ...c, enabled, rarities: suggestedValues(snap.rarities) } : { ...c, enabled })}
      />
      <p className="small muted">
        Players break spare copies down into a material and make the locked cards they want with it. {copies ? "Copies a deck cannot use are spare." : "Every copy after the first is spare."} Crafting works while card packs are on.
      </p>
      {c.enabled && (
        <>
          <div className="row wrap">
            <label>
              Name of the material
              <input aria-label="Name of the material" maxLength={60} value={c.name} disabled={disabled} onChange={(e) => onChange({ ...c, name: e.target.value })} />
            </label>
            <label>
              Symbol
              <input aria-label="Material symbol" placeholder="none" maxLength={4} size={5} value={c.icon ?? ""} disabled={disabled} onChange={(e) => onChange({ ...c, icon: e.target.value })} />
            </label>
            <NumberInput label="A foil or special version gives (% of a normal one)" value={c.foilPercent} min={0} max={10000} disabled={disabled} onChange={(v) => onChange({ ...c, foilPercent: clamp(v, 10000) })} />
          </div>
          {!c.name.trim() && <p className="small danger-text">The material needs a name.</p>}
          <table className="table craft-table" aria-label="Crafting amounts">
            <thead>
              <tr>
                <th scope="col">Rarity</th>
                <th scope="col">Breaking a copy down</th>
                <th scope="col">Making a copy</th>
              </tr>
            </thead>
            <tbody>
              {snap.rarities.map((r) => (
                <ValueRow key={r.id} name={r.name} value={c.rarities?.[r.id] ?? c.other} disabled={disabled} onChange={(v) => onChange({ ...c, rarities: { ...c.rarities, [r.id]: v } })} />
              ))}
              <ValueRow name={snap.rarities.length ? "Cards without a rarity" : "Every card"} value={c.other} disabled={disabled} onChange={(other) => onChange({ ...c, other })} />
            </tbody>
          </table>
          <Check label="Players may break down copies they still need too" checked={!!c.anyCopy} disabled={disabled} onChange={(anyCopy) => onChange({ ...c, anyCopy })} />
        </>
      )}
    </div>
  );
}
