// The game's currencies next to the shop's own: what each is called, how
// matches pay it, and whether it belongs to an event. The Rewards and Shop
// pages both edit them here.
import { useContext } from "react";
import type { Asset } from "../api/types";
import { ImageSelect } from "../components/ImageSelect";
import { Check, NumberInput } from "../setup/controls";
import { eventOf } from "../live/model";
import { DatesField, EventDays, addDays, today } from "../shop/dates";
import type { GameCurrency } from "./goalTypes";
import { newCurrency } from "./goals";

const MAX = 1_000_000;
const clamp = (v: number | null, max: number) => Math.max(0, Math.min(max, Math.round(v ?? 0)));

export function CurrencyEditor({ list, images = [], onChange, onRemove, disabled }: { list: GameCurrency[]; images?: Asset[]; onChange: (l: GameCurrency[]) => void; onRemove: (c: GameCurrency) => void; disabled?: boolean }) {
  const live = useContext(EventDays);
  const eventCurrency = (): GameCurrency => {
    const now = today();
    return { ...newCurrency(list.length), currency: { ...newCurrency(list.length).currency, name: "Event tokens" }, dates: { from: now, until: addDays(now, 13) }, expires: true };
  };
  return (
    <div className="stack">
      {list.map((c) => {
        const edit = (next: GameCurrency) => onChange(list.map((x) => (x.id === c.id ? next : x)));
        const setC = (patch: Partial<GameCurrency["currency"]>) => edit({ ...c, currency: { ...c.currency, ...patch } });
        const event = eventOf(live, "currencies", c.id);
        const num = (key: "starting" | "perWin" | "perLoss" | "perMatch" | "minTurns", label: string, max: number) => <NumberInput label={label} value={c.currency[key] ?? 0} min={0} max={max} disabled={disabled} onChange={(v) => setC({ [key]: clamp(v, max) })} />;
        return (
          <fieldset key={c.id} className="stack tight" aria-label={c.currency.name || "Currency"}>
            <div className="row wrap">
              <label>
                Name
                <input value={c.currency.name} maxLength={60} disabled={disabled} onChange={(e) => setC({ name: e.target.value })} />
              </label>
              <label>
                Symbol
                <input value={c.currency.icon ?? ""} placeholder="none" maxLength={4} size={5} disabled={disabled} onChange={(e) => setC({ icon: e.target.value })} />
              </label>
              <label>
                Picture
                <ImageSelect label={`Picture of ${c.currency.name || "the currency"}`} kind="icons" value={c.currency.iconAssetId ?? null} images={images} disabled={disabled} emptyLabel="None, the symbol shows" onChange={(id) => setC({ iconAssetId: id ?? undefined })} />
              </label>
              <button type="button" className="danger" disabled={disabled} aria-label={`Delete ${c.currency.name}`} onClick={() => onRemove(c)}>
                Delete
              </button>
            </div>
            <div className="row wrap">
              {num("starting", c.dates ? "Players start with" : "A new player has", MAX)}
              {num("perWin", "Per win", MAX)}
              {num("perLoss", "Per loss", MAX)}
              {num("perMatch", "Per finished match", MAX)}
              {num("minTurns", "Earned from turn", 1000)}
            </div>
            <DatesField
              label="Only for an event"
              of={c.currency.name || "the currency"}
              member={["currencies", c.id]}
              canRepeat
              value={c.dates}
              disabled={disabled}
              onChange={(dates) => {
                const { dates: _d, expires, ...rest } = c;
                edit(dates ? { ...rest, dates, ...((c.dates ? expires : true) ? { expires: true } : {}) } : rest);
              }}
            />
            {c.dates && !event && (
              <>
                <Check label="What is left is gone after the last day" checked={!!c.expires} disabled={disabled} onChange={(on) => edit({ ...c, expires: on || undefined })} />
                {c.expires && !c.dates.until && <p className="small danger-text">Choose the last day.</p>}
                <p className="small muted">{c.expires ? "Matches and rewards pay it only on these days, and the next event starts anew. Give what it buys the same days." : "Matches pay it only on these days. Rewards of it work at any time, and players keep what they have."}</p>
              </>
            )}
            {!c.currency.name.trim() && <p className="small danger-text">The currency needs a name.</p>}
          </fieldset>
        );
      })}
      <div className="row wrap">
        <button type="button" disabled={disabled || list.length >= 20} onClick={() => onChange([...list, newCurrency(list.length)])}>
          Add a currency
        </button>
        <button type="button" disabled={disabled || list.length >= 20} onClick={() => onChange([...list, eventCurrency()])}>
          Add an event currency
        </button>
      </div>
    </div>
  );
}
