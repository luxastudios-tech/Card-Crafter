// Template designer: a text box that takes the height of its text, and what
// the components around it do to make room.
import type { Component, Grow, GrowHow, TemplateData } from "../api/types";
import { Check } from "../setup/controls";

const HOW: { how: GrowHow; label: string }[] = [
  { how: "move", label: "Moves out of the way" },
  { how: "shrink", label: "Gives up the room" },
  { how: "stretch", label: "Stretches with it" },
];

const overlap = (a: Component, b: Component) => Math.min(a.x + a.w, b.x + b.w) - Math.max(a.x, b.x);

/**
 * A starting point for a box: it grows towards the middle of the card; the
 * panel behind it stretches, what lies in between moves, and the first
 * picture gives up the room.
 */
export function suggestGrow(doc: TemplateData, c: Component): Grow {
  const down = c.y + c.h / 2 < doc.height * 0.55;
  const others: NonNullable<Grow["others"]> = [];
  // Distance from the box's growing edge to the other's near edge.
  const away = (o: Component) => (down ? o.y - (c.y + c.h) : c.y - (o.y + o.h));
  const beside = doc.components.filter((o) => o.id !== c.id && overlap(o, c) > Math.min(o.w, c.w) * 0.2);
  for (const o of beside) {
    const holds = o.x <= c.x + 2 && o.y <= c.y + 2 && o.x + o.w >= c.x + c.w - 2 && o.y + o.h >= c.y + c.h - 2;
    const wholeCard = o.w * o.h >= doc.width * doc.height * 0.8;
    if (holds && !wholeCard) others.push({ id: o.id, how: "stretch" });
  }
  const ahead = beside.filter((o) => !others.some((x) => x.id === o.id) && away(o) >= -Math.min(o.h, c.h) * 0.5).sort((a, b) => away(a) - away(b));
  const picture = ahead.find((o) => o.kind === "image" && o.h > c.h * 0.5);
  const moving = picture ? ahead.filter((o) => o !== picture && away(o) < away(picture)) : ahead;
  others.push(...moving.map((o) => ({ id: o.id, how: "move" as const })));
  let room: number;
  if (picture) {
    others.push({ id: picture.id, how: "shrink" });
    room = picture.h * 0.6;
  } else {
    const last = [c, ...moving].map((o) => (down ? doc.height - (o.y + o.h) : o.y));
    room = Math.max(0, Math.min(...last));
  }
  return { direction: down ? "down" : "up", min: c.h, max: Math.round(c.h + Math.max(room, c.h * 0.25)), others };
}

/** Keep the growing boxes' lists right when a component's key changes. */
export function renameInGrow(components: Component[], from: string, to: string): Component[] {
  if (from === to) return components;
  return components.map((c) => (c.grow?.others?.some((o) => o.id === from) ? { ...c, grow: { ...c.grow, others: c.grow.others.map((o) => (o.id === from ? { ...o, id: to } : o)) } } : c));
}

export function GrowInputs({ c, doc, disabled, onChange, onShow }: { c: Component; doc: TemplateData; disabled?: boolean; onChange: (g: Grow | undefined) => void; onShow?: () => void }) {
  const g = c.grow;
  const others = (g?.others ?? []).flatMap((o) => {
    const comp = doc.components.find((x) => x.id === o.id);
    return comp && comp.id !== c.id ? [{ ...o, comp }] : [];
  });
  const free = doc.components.filter((o) => o.id !== c.id && !others.some((x) => x.id === o.id));
  const set = (p: Partial<Grow>) => onChange({ ...g!, ...p });
  const setOthers = (list: { id: string; how: GrowHow }[]) => set({ others: list.map(({ id, how }) => ({ id, how })) });
  const height = (label: string, key: "min" | "max", lo: number, hi: number) => (
    <label className="prop-num">
      {label}
      <input
        type="number"
        min={lo}
        max={hi}
        value={Math.round(g![key])}
        disabled={disabled}
        onChange={(e) => {
          const v = Number(e.target.value);
          if (e.target.value === "" || Number.isNaN(v)) return;
          const n = Math.min(8000, Math.max(0, v));
          set(key === "min" ? { min: n, max: Math.max(g!.max, n, 1) } : { max: Math.max(1, n), min: Math.min(g!.min, Math.max(1, n)) });
        }}
      />
    </label>
  );
  return (
    <fieldset>
      <legend>Self-arranging</legend>
      <Check label="Grow with its text" checked={!!g} disabled={disabled} onChange={(on) => onChange(on ? suggestGrow(doc, c) : undefined)} />
      {g && (
        <>
          <div className="row wrap">
            <label>
              Grows
              <select aria-label="Grows" value={g.direction} disabled={disabled} onChange={(e) => set({ direction: e.target.value as Grow["direction"] })}>
                <option value="down">Down</option>
                <option value="up">Up</option>
              </select>
            </label>
            {height("Lowest", "min", 0, 8000)}
            {height("Highest", "max", 1, 8000)}
          </div>
          <small className="muted">Lowest 0 closes the box when it has no text. Past the highest, the text shrinks as usual.</small>
          {others.length > 0 && (
            <ul className="grow-others" aria-label="Makes room">
              {others.map((o) => (
                <li key={o.id} className="row">
                  <span className="grow">{o.comp.name || o.id}</span>
                  <select
                    aria-label={`${o.comp.name || o.id} makes room`}
                    value={o.how}
                    disabled={disabled}
                    onChange={(e) => setOthers(e.target.value ? others.map((x) => (x.id === o.id ? { ...x, how: e.target.value as GrowHow } : x)) : others.filter((x) => x.id !== o.id))}
                  >
                    {HOW.map((h) => (
                      <option key={h.how} value={h.how}>
                        {h.label}
                      </option>
                    ))}
                    <option value="">Stays where it is</option>
                  </select>
                </li>
              ))}
            </ul>
          )}
          {free.length > 0 && (
            <select aria-label="Another component makes room" value="" disabled={disabled} onChange={(e) => e.target.value && setOthers([...others, { id: e.target.value, how: "move" }])}>
              <option value="">Another component makes room…</option>
              {free.map((o) => (
                <option key={o.id} value={o.id}>
                  {o.name || o.id}
                </option>
              ))}
            </select>
          )}
          {onShow && (
            <button type="button" onClick={onShow}>
              Show it on the preview card
            </button>
          )}
        </>
      )}
    </fieldset>
  );
}
