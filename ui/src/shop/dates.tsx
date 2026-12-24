// Limited time: the days something is on sale, or a currency is earned. Days
// are the player's own, as `2026-12-31`, and such texts sort like the days
// they name (setup/dates.rs says the same).
import { createContext, useContext } from "react";
import type { Dates } from "../api/types";
import { eventOf, type MemberKind } from "../live/model";
import type { LiveRules } from "../live/types";
import { Check } from "../setup/controls";

/** Days a preview pretends to be ahead of the computer's clock. */
let ahead = 0;
export const setAhead = (days: number) => {
  ahead = days;
};
/** Now, as the game sees it. */
export function clock(): Date {
  const d = new Date();
  if (ahead) d.setDate(d.getDate() + ahead);
  return d;
}

export function today(now = clock()): string {
  const two = (n: number) => String(n).padStart(2, "0");
  return `${now.getFullYear()}-${two(now.getMonth() + 1)}-${two(now.getDate())}`;
}
const asDate = (day: string) => new Date(`${day}T12:00:00`);
export const addDays = (day: string, n: number) => {
  const d = asDate(day);
  d.setDate(d.getDate() + n);
  return today(d);
};
/** The same day `n` years on; the 29th of February becomes the 28th. */
const yearsOn = (day: string, n: number) => {
  const year = Number(day.slice(0, 4)) + n;
  const leap = new Date(year, 1, 29).getMonth() === 1;
  return `${String(year).padStart(4, "0")}${day.slice(4) === "-02-29" && !leap ? "-02-28" : day.slice(4)}`;
};

/** The days `day` is one of, or the ones that come next, with the right year; undefined: over. */
export function upcoming(d: Dates | undefined, day = today()): Dates | undefined {
  if (!d) return {};
  if (!d.yearly || !d.from || !d.until) return !d.until || day <= d.until ? { from: d.from, until: d.until } : undefined;
  const first = Math.max(0, Number(day.slice(0, 4)) - Number(d.from.slice(0, 4)) - 1);
  for (let n = first; n < first + 4; n++) {
    const until = yearsOn(d.until, n);
    if (until >= day) return { from: yearsOn(d.from, n), until };
  }
  return undefined;
}
/** The days `day` is one of. */
export function running(d: Dates | undefined, day = today()): Dates | undefined {
  const r = upcoming(d, day);
  return r && (!r.from || r.from <= day) ? r : undefined;
}

export const isOn = (d: Dates | undefined, day = today()) => !!running(d, day);

const short = (day: string, now: string) => {
  const d = asDate(day);
  return Number.isNaN(d.getTime()) ? day : d.toLocaleDateString(undefined, { day: "numeric", month: "short", ...(day.slice(0, 4) !== now.slice(0, 4) ? { year: "numeric" } : {}) });
};

/** For players, while it lasts: how long is left. */
export function timeLeft(d: Dates | undefined, now = today()): string | null {
  const until = upcoming(d, now)?.until;
  if (!until) return d?.until ? "Last day" : null;
  const days = Math.round((asDate(until).getTime() - asDate(now).getTime()) / 86400000);
  return days <= 0 ? "Last day" : days < 7 ? `${days + 1} days left` : `Until ${short(until, now)}`;
}

/** For the creator: when it is there, and whether that is now. */
export function whenText(d: Dates | undefined, now = today()): string | null {
  if (!d || (!d.from && !d.until)) return null;
  const r = upcoming(d, now);
  if (!r) return `Ended ${short(d.until!, now)}`;
  const every = d.yearly ? ", every year" : "";
  if (r.from && r.from > now) return `Starts ${short(r.from, now)}${every}`;
  return `${timeLeft(r, now) ?? `Since ${short(r.from!, now)}`}${every}`;
}

/** The game's events, so a field shows when the days are an event's. */
export const EventDays = createContext<LiveRules | undefined>(undefined);

/** "Limited time" with a first and a last day; `of` names the thing for screen readers. */
export function DatesField({ value, onChange, disabled, of, label = "Limited time", fixed, canRepeat, member }: { value: Dates | undefined; onChange: (d: Dates | undefined) => void; disabled?: boolean; of: string; label?: string; /** The switch is somewhere else. */ fixed?: boolean; canRepeat?: boolean; /** What an event may hold this as. */ member?: [MemberKind, string] }) {
  const live = useContext(EventDays);
  const event = member && eventOf(live, ...member);
  const now = today();
  if (event)
    return (
      <span className="small muted dates">
        Follows the event <strong>{event.name}</strong>: {whenText(event.dates, now) ?? "always there"}. Change its days under Events.
      </span>
    );
  const set = (patch: Dates) => {
    const next = { ...value, ...patch };
    const out: Dates = { ...(next.from ? { from: next.from } : {}), ...(next.until ? { until: next.until } : {}), ...(next.yearly && next.from && next.until ? { yearly: true } : {}) };
    onChange(out);
  };
  const back = value?.from && value.until && value.until < value.from;
  const tooLong = value?.yearly && value.from && value.until && value.until >= yearsOn(value.from, 1);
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
          {canRepeat && <Check label="Every year" checked={!!value.yearly} disabled={disabled || !value.from || !value.until} onChange={(yearly) => set({ yearly })} />}
          <span className={`small ${back || tooLong ? "danger-text" : "muted"}`}>{back ? "The last day is before the first." : tooLong ? "What comes back every year lasts less than a year." : (whenText(value, now) ?? "No days yet, so it is always there.")}</span>
        </>
      )}
    </span>
  );
}
