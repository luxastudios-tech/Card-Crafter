// The boss part of a computer opponent: what it starts with, how much
// stronger it is against more players, and the phases of the fight.
import type { Card, SetupSnapshot } from "../api/types";
import { AbilityListEditor } from "../effects/AbilityEditor";
import { AbilityNamesContext } from "../effects/names";
import { STYLE_SLIDERS, type BossData, type BossPhase, type PhaseAt } from "./model";

const BOSS_NAMES = { results: [], memory: [], state: true, boss: true };
const MAX_PHASES = 10;

function Amount({ label, value, onChange, min, max, disabled, placeholder }: { label: string; value: number | undefined; onChange: (n: number | undefined) => void; min?: number; max?: number; disabled?: boolean; placeholder?: string }) {
  return <input type="number" aria-label={label} value={value ?? ""} min={min} max={max} disabled={disabled} placeholder={placeholder} onChange={(e) => onChange(e.target.value === "" ? undefined : Math.round(Number(e.target.value)))} />;
}

/** The resource a player loses at 0, else the first one. */
export function bossResource(snap: SetupSnapshot): string {
  const ends = snap.rules.winConditions ?? [];
  const falls = ends.find((c) => c.type === "resourceAtOrBelow");
  return (falls && "resourceId" in falls ? falls.resourceId : undefined) ?? snap.resources[0]?.id ?? "";
}

/** A new phase that begins later than the ones there are. */
function newPhase(phases: BossPhase[]): BossPhase {
  const used = new Set(phases.map((p) => p.id));
  let n = 1;
  while (used.has(`phase_${n}`)) n++;
  const last = phases[phases.length - 1]?.at;
  const at: PhaseAt = last?.kind === "amount" ? { kind: "amount", amount: Math.max(1, Math.floor(last.amount / 2)) } : { kind: "percent", percent: last ? Math.max(1, Math.floor(last.percent / 2)) : 50 };
  return { id: `phase_${n}`, name: `Phase ${phases.length + 1}`, at };
}

export function BossEditor({ value, onChange, snap, cards, disabled }: { value: BossData | undefined; onChange: (b: BossData | undefined) => void; snap: SetupSnapshot; cards: Card[]; disabled?: boolean }) {
  const toggle = (
    <label className="check">
      <input
        type="checkbox"
        checked={!!value}
        disabled={disabled || (!value && snap.resources.length === 0)}
        onChange={(e) => onChange(e.target.checked ? { resource: bossResource(snap) } : undefined)}
      />
      This opponent is a boss
    </label>
  );
  if (!value) {
    return (
      <>
        {toggle}
        {snap.resources.length === 0 && <small className="muted">Make a resource first, such as Health: a boss falls as it loses it.</small>}
      </>
    );
  }
  const set = (patch: Partial<BossData>) => onChange({ ...value, ...patch });
  const per = value.perPlayer ?? {};
  const phases = value.phases ?? [];
  const setPhase = (i: number, patch: Partial<BossPhase>) => set({ phases: phases.map((p, j) => (j === i ? { ...p, ...patch } : p)) });
  const rn = snap.resources.find((r) => r.id === value.resource)?.name ?? "of it";
  const playZones = snap.rules.zones.filter((z) => z.role === "play");

  return (
    <AbilityNamesContext.Provider value={BOSS_NAMES}>
      <div className="stack">
        {toggle}
        <div className="row wrap">
          <label>
            It is beaten by losing its
            <select aria-label="Boss resource" value={value.resource} disabled={disabled} onChange={(e) => set({ resource: e.target.value })}>
              {!snap.resources.some((r) => r.id === value.resource) && <option value={value.resource}>(missing resource)</option>}
              {snap.resources.map((r) => (
                <option key={r.id} value={r.id}>
                  {r.name}
                </option>
              ))}
            </select>
          </label>
          <label>
            It starts with
            <Amount label={`Boss starting ${rn}`} value={value.amount} min={1} disabled={disabled} placeholder="Same as a player" onChange={(amount) => set({ amount })} />
          </label>
        </div>
        <label>
          Players who fight it together
          <select aria-label="Turns of the players who fight it" value={value.turns ?? ""} disabled={disabled} onChange={(e) => set({ turns: (e.target.value || undefined) as BossData["turns"] })}>
            <option value="">{snap.rules.teams ? "take turns as the game's teams do" : "have one turn together, then the boss has its turn"}</option>
            {snap.rules.teams && <option value="together">have one turn together, then the boss has its turn</option>}
            <option value="alternate">have turns of their own, with a turn of the boss after each</option>
          </select>
          <small className="muted">One to three players can fight a boss on one device. They win together when it falls, and lose when all of them are out.</small>
        </label>
        <fieldset>
          <legend>For each player beyond the first</legend>
          <div className="row wrap">
            <label>
              More {rn}
              <Amount label={`Boss ${rn} for each extra player`} value={per.amount} min={0} disabled={disabled} onChange={(amount) => set({ perPlayer: { ...per, amount } })} />
            </label>
            <label>
              More cards at the start
              <Amount label="Boss cards at the start for each extra player" value={per.startCards} min={0} max={20} disabled={disabled} onChange={(startCards) => set({ perPlayer: { ...per, startCards } })} />
            </label>
            <label>
              More cards each turn
              <Amount label="Boss cards each turn for each extra player" value={per.cardsPerTurn} min={0} max={5} disabled={disabled} onChange={(cardsPerTurn) => set({ perPlayer: { ...per, cardsPerTurn } })} />
            </label>
          </div>
        </fieldset>
        <small className="muted">Its deck, extra cards each turn, extra resources and talk lines are set in the other parts of this page. In the boss&apos;s abilities, &quot;you&quot; is the boss.</small>
        <details>
          <summary>Abilities it always has ({value.abilities?.length ?? 0})</summary>
          <AbilityListEditor label="Boss abilities" value={value.abilities ?? []} snap={snap} disabled={disabled} onChange={(abilities) => set({ abilities })} />
        </details>

        <div>
          <strong>Phases</strong>
          <p className="muted small">Each phase begins once, when the boss has fallen far enough. What it changes stays for the rest of the fight.</p>
        </div>
        {phases.map((p, i) => {
          const label = p.name.trim() || `Phase ${i + 1}`;
          const summon = p.summon ?? [];
          const style = p.style ?? {};
          return (
            <fieldset key={p.id} aria-label={`Boss phase ${i + 1}`}>
              <legend>{label}</legend>
              <div className="row wrap">
                <label>
                  Name
                  <input aria-label={`Phase ${i + 1} name`} value={p.name} maxLength={40} disabled={disabled} onChange={(e) => setPhase(i, { name: e.target.value })} />
                </label>
                <label>
                  Begins at
                  <Amount
                    label={`Phase ${i + 1} begins at`}
                    value={p.at.kind === "percent" ? p.at.percent : p.at.amount}
                    min={1}
                    max={p.at.kind === "percent" ? 99 : undefined}
                    disabled={disabled}
                    onChange={(n) => setPhase(i, { at: p.at.kind === "percent" ? { kind: "percent", percent: Math.min(99, Math.max(1, n ?? 1)) } : { kind: "amount", amount: Math.max(1, n ?? 1) } })}
                  />
                </label>
                <label>
                  Counted in
                  <select
                    aria-label={`Phase ${i + 1} counted in`}
                    value={p.at.kind}
                    disabled={disabled}
                    onChange={(e) => {
                      const full = value.amount ?? snap.resources.find((r) => r.id === value.resource)?.data.startingValue ?? 20;
                      const was = p.at;
                      if (e.target.value === was.kind) return;
                      setPhase(i, {
                        at: was.kind === "percent" ? { kind: "amount", amount: Math.max(1, Math.floor((full * was.percent) / 100)) } : { kind: "percent", percent: Math.min(99, Math.max(1, Math.round((was.amount / Math.max(1, full)) * 100))) },
                      });
                    }}
                  >
                    <option value="percent">% of its starting {rn}</option>
                    <option value="amount">{rn}</option>
                  </select>
                </label>
                <button type="button" className="danger-text" disabled={disabled} aria-label={`Remove ${label}`} onClick={() => set({ phases: phases.filter((_, j) => j !== i) })}>
                  Remove phase
                </button>
              </div>
              <label>
                What it says (optional)
                <input aria-label={`Phase ${i + 1} line`} value={p.line ?? ""} maxLength={200} disabled={disabled} onChange={(e) => setPhase(i, { line: e.target.value })} />
              </label>
              <label>
                Cards it draws
                <Amount label={`Phase ${i + 1} cards drawn`} value={p.draw} min={0} max={20} disabled={disabled} onChange={(draw) => setPhase(i, { draw })} />
              </label>
              <div className="stack tight" role="group" aria-label={`${label}: cards it brings in`}>
                <small className="muted">Cards it brings into play for free</small>
                {summon.map((c, k) => {
                  const change = (patch: Partial<(typeof summon)[number]>) => setPhase(i, { summon: summon.map((x, j) => (j === k ? { ...x, ...patch } : x)) });
                  const card = cards.find((x) => x.id === c.cardId);
                  return (
                    <div key={k} className="row wrap">
                      <Amount label={`${label} card ${k + 1} copies`} value={c.count} min={1} max={20} disabled={disabled} onChange={(n) => change({ count: Math.min(20, Math.max(1, n ?? 1)) })} />
                      <select aria-label={`${label} card ${k + 1}`} value={c.cardId} disabled={disabled} onChange={(e) => change({ cardId: e.target.value })}>
                        {!card && <option value={c.cardId}>(missing card)</option>}
                        {cards.map((x) => (
                          <option key={x.id} value={x.id}>
                            {x.name}
                          </option>
                        ))}
                      </select>
                      {playZones.length > 1 && (
                        <select aria-label={`${label} card ${k + 1} zone`} value={c.zone ?? ""} disabled={disabled} onChange={(e) => change({ zone: e.target.value || undefined })}>
                          <option value="">Where it is normally played</option>
                          {playZones.map((z) => (
                            <option key={z.id} value={z.id}>
                              {z.name}
                            </option>
                          ))}
                        </select>
                      )}
                      <button type="button" className="danger-text" disabled={disabled} aria-label={`Remove ${label} card ${k + 1}`} onClick={() => setPhase(i, { summon: summon.filter((_, j) => j !== k) })}>
                        Remove
                      </button>
                    </div>
                  );
                })}
                <div>
                  <button type="button" disabled={disabled || cards.length === 0 || summon.length >= 10} aria-label={`Add a card to ${label}`} onClick={() => setPhase(i, { summon: [...summon, { cardId: cards[0].id, count: 1 }] })}>
                    Add a card
                  </button>
                </div>
              </div>
              <details>
                <summary>How it plays from here ({Object.values(style).filter((x) => x !== undefined).length} changed)</summary>
                {STYLE_SLIDERS.map((sl) => {
                  const v = style[sl.key];
                  return (
                    <div key={sl.key} className="opponent-slider">
                      <label className="check" title={sl.help}>
                        <input type="checkbox" checked={v !== undefined} disabled={disabled} onChange={(e) => setPhase(i, { style: { ...style, [sl.key]: e.target.checked ? sl.max : undefined } })} />
                        Change {sl.label.toLowerCase()}
                      </label>
                      {v !== undefined && (
                        <div className="row opponent-slider-ends">
                          <small className="muted">{sl.low}</small>
                          <input type="range" aria-label={`Phase ${i + 1} ${sl.label.toLowerCase()}`} min={sl.min} max={sl.max} step={0.1} value={v} disabled={disabled} onChange={(e) => setPhase(i, { style: { ...style, [sl.key]: Number(e.target.value) } })} />
                          <small className="muted">{sl.high}</small>
                        </div>
                      )}
                    </div>
                  );
                })}
              </details>
              <details>
                <summary>Abilities it gains ({p.abilities?.length ?? 0})</summary>
                <AbilityListEditor label={`Abilities of ${label}`} value={p.abilities ?? []} snap={snap} disabled={disabled} onChange={(abilities) => setPhase(i, { abilities })} />
              </details>
            </fieldset>
          );
        })}
        <div>
          <button type="button" disabled={disabled || phases.length >= MAX_PHASES} onClick={() => set({ phases: [...phases, newPhase(phases)] })}>
            Add phase
          </button>
        </div>
      </div>
    </AbilityNamesContext.Provider>
  );
}
