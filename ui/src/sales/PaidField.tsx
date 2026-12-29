// A price in real money, in the shop editor.
import { useState } from "react";
import { Link } from "react-router-dom";
import type { Paid } from "../campaigns/types";
import { CURRENCIES, digits, MAX_AMOUNT } from "./paid";

const LAST = "homebrew.sales.currency";
/** What selling begins with: the currency used last. */
export const firstPaid = (): Paid => {
  const currency = localStorage.getItem(LAST) ?? "USD";
  return { amount: 5 * 10 ** digits(currency) - (digits(currency) ? 1 : 0), currency };
};

export function PaidField({ label, value: v, disabled, onChange }: { label: string; value: Paid; disabled?: boolean; onChange: (p: Paid) => void }) {
  const d = digits(v.currency);
  const amount = (n: number, unit: number) => Math.max(1, Math.min(MAX_AMOUNT, Math.round(n * 10 ** unit)));
  const shown = (v.amount / 10 ** d).toFixed(d);
  /** Half a number, such as "4.", while it is typed. */
  const [typing, setTyping] = useState<string | null>(null);
  return (
    <span className="row wrap">
      <label>
        {label}
        <input
          className="narrow"
          inputMode="decimal"
          value={typing ?? shown}
          disabled={disabled}
          onChange={(e) => {
            setTyping(e.target.value);
            const n = Number(e.target.value.trim().replace(",", "."));
            if (n > 0) onChange({ ...v, amount: amount(n, d) });
          }}
          onBlur={() => setTyping(null)}
        />
      </label>
      <label>
        Currency
        <select
          aria-label={`${label}: currency`}
          value={v.currency}
          disabled={disabled}
          onChange={(e) => {
            const currency = e.target.value;
            localStorage.setItem(LAST, currency);
            // 4.99 stays 4.99, whatever the smallest unit is.
            onChange({ ...v, currency, amount: amount(v.amount / 10 ** d, digits(currency)) });
          }}
        >
          {(CURRENCIES.includes(v.currency) ? CURRENCIES : [v.currency, ...CURRENCIES]).map((c) => (
            <option key={c}>{c}</option>
          ))}
        </select>
      </label>
    </span>
  );
}

/** The page where just this is sold, and what else a creator should know. */
export function PaidDetails({ value: v, disabled, onChange }: { value: Paid; disabled?: boolean; onChange: (p: Paid) => void }) {
  return (
    <div className="stack tight">
      <label>
        Page where players buy this
        <input value={v.page ?? ""} maxLength={500} placeholder="The page set under Sales" disabled={disabled} onChange={(e) => onChange({ amount: v.amount, currency: v.currency, ...(e.target.value.trim() ? { page: e.target.value } : {}) })} />
      </label>
      <p className="small muted">
        Players pay on your page and enter the code you give them. The price here is only shown, so keep it the same as on your page. <Link to="/sales">Set up your store and make codes under Sales</Link>.
      </p>
    </div>
  );
}
