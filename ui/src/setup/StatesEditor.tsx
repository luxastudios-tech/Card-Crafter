// Game setup, Rules, Match states: things about the whole match that stay
// until they change, such as weather, day and night or a threat level.
import type { GameRules, MatchStateDef, SetupSnapshot, StateValue } from "../api/types";
import { AbilityListEditor } from "../effects/AbilityEditor";
import { AbilityNamesContext } from "../effects/names";
import { ColorInput, MoveButtons, moveItem, NumberInput } from "./controls";
import { slugify } from "./format";

const STATE_NAMES = { results: [], memory: [], state: true };
const DEFAULT_COLOR = "#4a7fb5";

const free = (base: string, used: string[]) => {
  let id = base;
  for (let n = 2; used.includes(id); n++) id = `${base}_${n}`;
  return id;
};

const value = (name: string, color: string, description = ""): StateValue => ({ id: slugify(name, "value"), name, color, ...(description ? { description } : {}) });

/** Starting points. Every part of them can be changed. */
export const STATE_STARTS: { label: string; make: () => MatchStateDef }[] = [
  { label: "Weather", make: () => ({ id: "weather", name: "Weather", values: [value("Clear", "#e0a526"), value("Rain", "#3f7fc4"), value("Storm", "#6b5bab")] }) },
  { label: "Day and night", make: () => ({ id: "time", name: "Time", values: [value("Day", "#e0a526"), value("Night", "#3d4a86")], advance: { every: "round" } }) },
  { label: "Threat level", make: () => ({ id: "threat", name: "Threat", color: "#b5483a", min: 0, max: 10, advance: { every: "round" } }) },
  { label: "Something else", make: () => ({ id: "state", name: "State", values: [value("First", "#4a7fb5"), value("Second", "#5a9367")] }) },
];

export function statesSummary(rules: GameRules): string {
  const list = rules.states ?? [];
  return list.length ? list.map((s) => s.name).join(", ") : "none";
}

function clean<T extends object>(x: T): T {
  const out = { ...x } as Record<string, unknown>;
  for (const [k, v] of Object.entries(out)) if (v === undefined || v === "" || (Array.isArray(v) && v.length === 0)) delete out[k];
  return out as T;
}

export function StatesEditor({ rules, snap, onChange, disabled }: { rules: GameRules; snap: SetupSnapshot; onChange: (s: MatchStateDef[] | undefined) => void; disabled?: boolean }) {
  const list = rules.states ?? [];
  // Abilities here can already name states that are not saved yet.
  const draft: SetupSnapshot = { ...snap, rules };
  const set = (next: MatchStateDef[]) => onChange(next.length ? next : undefined);
  const setState = (i: number, patch: Partial<MatchStateDef>) => set(list.map((s, j) => (j === i ? { ...clean({ ...s, ...patch }), id: patch.id ?? s.id, name: patch.name ?? s.name } : s)));
  const saved = (id: string) => (snap.rules.states ?? []).find((s) => s.id === id);

  return (
    <AbilityNamesContext.Provider value={STATE_NAMES}>
      <p className="muted small">
        Something about the whole match that everyone shares and that stays until it changes. It can have abilities that work for every player, and cards can check it and change it. In a state&apos;s abilities, &quot;you&quot; is the player the event is about, or else the player whose turn it is.
      </p>
      {list.map((s, i) => {
        const number = !s.values?.length;
        const setValue = (k: number, patch: Partial<StateValue>) => setState(i, { values: (s.values ?? []).map((v, j) => (j === k ? { ...clean({ ...v, ...patch }), id: patch.id ?? v.id, name: patch.name ?? v.name } : v)) });
        return (
          <fieldset key={i} aria-label={`State ${s.name}`}>
            <legend>{s.name || "State"}</legend>
            <div className="row wrap">
              <label>
                Name
                <input
                  value={s.name}
                  maxLength={40}
                  disabled={disabled}
                  onChange={(e) =>
                    // The key follows the name until it is saved: abilities use it.
                    setState(i, { name: e.target.value, ...(saved(s.id) ? {} : { id: free(slugify(e.target.value, "state"), list.filter((_, j) => j !== i).map((x) => x.id)) }) })
                  }
                />
              </label>
              <label className="grow">
                What it does, for the players (optional)
                <input value={s.description ?? ""} maxLength={500} disabled={disabled} onChange={(e) => setState(i, { description: e.target.value })} />
              </label>
              {number && <ColorInput label={`${s.name} color`} value={s.color ?? DEFAULT_COLOR} disabled={disabled} onChange={(color) => setState(i, { color })} />}
              <MoveButtons index={i} length={list.length} label="state" disabled={disabled} onMove={(a, b) => set(moveItem(list, a, b))} />
              <button type="button" className="danger" disabled={disabled} onClick={() => set(list.filter((_, j) => j !== i))}>
                Remove {s.name}
              </button>
            </div>
            <div className="row wrap">
              <label>
                It is
                <select
                  value={number ? "number" : "values"}
                  disabled={disabled}
                  onChange={(e) => setState(i, e.target.value === "number" ? { values: undefined, start: 0 } : { values: [value("First", "#4a7fb5"), value("Second", "#5a9367")], start: undefined, min: undefined, max: undefined, color: undefined })}
                >
                  <option value="values">One of a list</option>
                  <option value="number">A number</option>
                </select>
              </label>
              {number ? (
                <>
                  <NumberInput label="Starts at" value={s.start ?? 0} disabled={disabled} onChange={(v) => setState(i, { start: v || undefined })} />
                  <NumberInput label="Smallest" value={s.min ?? null} allowEmpty disabled={disabled} onChange={(v) => setState(i, { min: v ?? undefined })} />
                  <NumberInput label="Largest" value={s.max ?? null} allowEmpty disabled={disabled} onChange={(v) => setState(i, { max: v ?? undefined })} />
                </>
              ) : (
                <label>
                  Starts as
                  <select value={s.start ?? 0} disabled={disabled} onChange={(e) => setState(i, { start: Number(e.target.value) || undefined })}>
                    {(s.values ?? []).map((v, k) => (
                      <option key={k} value={k}>
                        {v.name}
                      </option>
                    ))}
                  </select>
                </label>
              )}
              <label>
                Changes by itself
                <select value={s.advance?.every ?? ""} disabled={disabled} onChange={(e) => setState(i, { advance: e.target.value ? { ...s.advance, every: e.target.value as "turn" | "round" } : undefined })}>
                  <option value="">Never</option>
                  <option value="turn">Every turn</option>
                  <option value="round">Every round (once everyone had a turn)</option>
                </select>
              </label>
              {s.advance && <NumberInput label={number ? "By" : "Values to move on"} value={s.advance.by ?? 1} disabled={disabled} onChange={(v) => setState(i, { advance: { every: s.advance!.every, ...(v === null || v === 1 ? {} : { by: v }) } })} />}
            </div>
            {!number && (
              <div className="stack">
                {(s.values ?? []).map((v, k) => (
                  <details key={k} className="condition" open={!!v.abilities?.length || undefined}>
                    <summary>
                      {v.name || "Value"}
                      {v.abilities?.length ? ` (${v.abilities.length === 1 ? "1 ability" : `${v.abilities.length} abilities`})` : ""}
                    </summary>
                    <div className="row wrap">
                      <label>
                        Value name
                        <input
                          value={v.name}
                          maxLength={40}
                          disabled={disabled}
                          onChange={(e) =>
                            setValue(k, {
                              name: e.target.value,
                              ...(saved(s.id)?.values?.some((x) => x.id === v.id) ? {} : { id: free(slugify(e.target.value, "value"), (s.values ?? []).filter((_, j) => j !== k).map((x) => x.id)) }),
                            })
                          }
                        />
                      </label>
                      <label className="grow">
                        What it does, for the players (optional)
                        <input value={v.description ?? ""} maxLength={500} disabled={disabled} onChange={(e) => setValue(k, { description: e.target.value })} />
                      </label>
                      <ColorInput label={`${v.name} color`} value={v.color ?? DEFAULT_COLOR} disabled={disabled} onChange={(color) => setValue(k, { color })} />
                      <button
                        type="button"
                        className="icon minus"
                        aria-label={`Remove value ${v.name}`}
                        title={`Remove value ${v.name}`}
                        disabled={disabled || (s.values ?? []).length <= 1}
                        onClick={() => setState(i, { values: (s.values ?? []).filter((_, j) => j !== k), start: undefined })}
                      >
                        −
                      </button>
                    </div>
                    <p className="muted small">These abilities work only while it is {v.name}:</p>
                    <AbilityListEditor value={v.abilities ?? []} snap={draft} disabled={disabled} label={`Abilities of ${v.name}`} onChange={(abilities) => setValue(k, { abilities })} />
                  </details>
                ))}
                <div>
                  <button
                    type="button"
                    disabled={disabled || (s.values ?? []).length >= 50}
                    onClick={() => {
                      const name = `Value ${(s.values ?? []).length + 1}`;
                      setState(i, { values: [...(s.values ?? []), { id: free(slugify(name, "value"), (s.values ?? []).map((x) => x.id)), name, color: DEFAULT_COLOR }] });
                    }}
                  >
                    Add value
                  </button>
                </div>
              </div>
            )}
            <p className="muted small">{number ? "Its abilities (an ability's If can check the number):" : "Abilities that always work, whatever it is:"}</p>
            <AbilityListEditor value={s.abilities ?? []} snap={draft} disabled={disabled} label={`Abilities of ${s.name}`} onChange={(abilities) => setState(i, { abilities })} />
          </fieldset>
        );
      })}
      <div className="row wrap" role="group" aria-label="Add a match state">
        <span className="muted small">Add:</span>
        {STATE_STARTS.map((t) => (
          <button
            key={t.label}
            type="button"
            disabled={disabled || list.length >= 20}
            onClick={() => {
              const s = t.make();
              const id = free(s.id, list.map((x) => x.id));
              const n = id.slice(s.id.length + 1);
              set([...list, { ...s, id, name: n ? `${s.name} ${n}` : s.name }]);
            }}
          >
            {t.label}
          </button>
        ))}
      </div>
    </AbilityNamesContext.Provider>
  );
}
