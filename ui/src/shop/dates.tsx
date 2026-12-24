// Limited time: the days something is on sale, or a currency is earned. Days
// are the player's own, as `2026-12-31`, and such texts sort like the days
// they name (setup/dates.rs says the same).
import type { Dates } from "../api/types";
import { Check } from "../setup/controls";

export function today(now = new Date()): string {
  const two = (n: number) => String(n).padStart(2, "0");
  return `${now.getFullYear()}-${two(now.getMonth() + 1)}-${two(now.getDate())}`;
}
const asDate = (day: string) => new Date(`${day}T12:00:00`);
export const addDays = (day: string, n: number) => {
  const d = asDate(day);
  d.setDate(d.getDate() + n);
  return today(d);
};

export const isOn = (d: Dates | undefined, day = today()) => !d || ((!d.from || d.from <= day) && (!d.until || day <= d.until));

const short = (day: string, now: string) => {
  const d = asDate(day);
  return Number.isNaN(d.getTime()) ? day : d.toLocaleDateString(undefined, { day: "numeric", month: "short", ...(day.slice(0, 4) !== now.slice(0, 4) ? { year: "numeric" } : {}) });
};

/** For players, while it lasts: how long is left. */
export function timeLeft(d: Dates | undefined, now = today()): string | null {
  if (!d?.until) return null;
  const days = Math.round((asDate(d.until).getTime() - asDate(now).getTime()) / 86400000);
  return days <= 0 ? "Last day" : days < 7 ? `${days + 1} days left` : `Until ${short(d.until, now)}`;
}

/** For the creator: when it is there, and whether that is now. */
export function whenText(d: Dates | undefined, now = today()): string | null {
  if (!d || (!d.from && !d.until)) return null;
  if (d.until && d.until < now) return `Ended ${short(d.until, now)}`;
  if (d.from && d.from > now) return `Starts ${short(d.from, now)}`;
  return timeLeft(d, now) ?? `Since ${short(d.from!, now)}`;
}

/** "Limited time" with a first and a last day; `of` names the thing for screen readers. */
export function DatesField({ value, onChange, disabled, of, label = "Limited time", fixed }: { value: Dates | undefined; onChange: (d: Dates | undefined) => void; disabled?: boolean; of: string; label?: string; /** The switch is somewhere else. */ fixed?: boolean }) {
  const set = (patch: Dates) => {
    const next = { ...value, ...patch };
    const out: Dates = { ...(next.from ? { from: next.from } : {}), ...(next.until ? { until: next.until } : {}) };
    onChange(out);
  };
  const now = today();
  const back = value?.from && value.until && value.until < value.from;
  return (
    <span className="row wrap dates" role="group" aria-label={`Days of ${of}`}>
      {!fixed && <Check label={label} checked={!!value} disabled={disabled} onChange={(on) => onChange(on ? { from: now, until: addDays(now, 13) } : undefined)} />}
      {value && (
        <>
          <label>
            First day
            <input type="date" value={value.from ?? ""} disabled={disabled} onChange={(e) => set({ from: e.target.value })} />
          </label>
          <label>
            Last day
            <input type="date" value={value.until ?? ""} min={value.from} disabled={disabled} onChange={(e) => set({ until: e.target.value })} />
          </label>
          <span className={`small ${back ? "danger-text" : "muted"}`}>{back ? "The last day is before the first." : (whenText(value, now) ?? "No days yet, so it is always there.")}</span>
        </>
      )}
    </span>
  );
}
