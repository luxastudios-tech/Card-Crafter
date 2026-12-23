// An amount in one of the game's currencies.
import type { GameRules } from "../api/types";
import { NumberInput } from "../setup/controls";
import { currencies } from "../progression/goals";
import type { Price } from "../progression/goalTypes";

export function PriceField({ label, value, rules, onChange, disabled, min = 0 }: { label: string; value: Price; rules: GameRules; onChange: (p: Price) => void; disabled?: boolean; min?: number }) {
  const money = currencies(rules);
  const now = value.currency ?? "";
  return (
    <span className="row wrap">
      <NumberInput label={label} value={value.amount} min={min} max={1000000} disabled={disabled} onChange={(v) => onChange({ ...value, amount: Math.max(min, Math.min(1000000, Math.round(v ?? min))) })} />
      <label>
        Currency
        <select aria-label={`${label}: currency`} value={now} disabled={disabled} onChange={(e) => onChange({ amount: value.amount, ...(e.target.value ? { currency: e.target.value } : {}) })}>
          {!money.some((m) => m.id === now) && <option value={now}>{money.length ? "A currency that is off" : "None yet"}</option>}
          {money.map((m) => (
            <option key={m.id} value={m.id}>
              {m.name}
            </option>
          ))}
        </select>
      </label>
    </span>
  );
}
