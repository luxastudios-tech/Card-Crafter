// Game setup, Rules, Combat: the combat system, in which players pick
// attackers and blockers and the match deals the damage.
import type { CombatSystem, GameRules, SetupSnapshot } from "../api/types";
import { attackField, healthField } from "../effects/abilityLibrary";
import { numberFieldOptions, phaseOptions, Pick, resourceOptions } from "../effects/controls";
import { Check, NumberInput } from "./controls";
import { lifeResource } from "./commonKeywords";

export function newCombatSystem(rules: GameRules, snap: SetupSnapshot): CombatSystem {
  const phase = rules.phases.find((p) => /attack|battle|combat|fight/i.test(p.name))?.id;
  const live = { ...snap, rules };
  return { ...(phase ? { phase } : {}), attack: attackField(live), health: healthField(live), resource: lifeResource(snap) ?? "", taps: true, fightBack: true };
}

/** The combat system without settings that say nothing. */
function tidy(c: CombatSystem): CombatSystem {
  const next = { ...c };
  for (const k of ["phase", "cardTypes", "defense", "atOnce", "maxBlockers", "excess", "once"] as const) if (!next[k] || (Array.isArray(next[k]) && !(next[k] as string[]).length)) delete next[k];
  if (next.reach?.kind === "anywhere") delete next.reach;
  return next;
}

export function CombatSystemEditor({ value, rules, snap, blocking, disabled, onChange, onAddCheck }: { value: CombatSystem; rules: GameRules; snap: SetupSnapshot; blocking: boolean; disabled?: boolean; onChange: (c: CombatSystem) => void; onAddCheck: (field: string) => void }) {
  const set = (patch: Partial<CombatSystem>) => onChange(tidy({ ...value, ...patch }));
  const fields = numberFieldOptions(snap);
  const reach = value.reach ?? { kind: "anywhere" as const };
  const board = rules.board;
  const dies = !value.health || (rules.stateChecks ?? []).some((c) => c.field === value.health && rules.zones.find((z) => z.id === c.moveTo)?.role === "discard");
  const healthName = fields.find((f) => f.value === value.health)?.label.replace(/ \(.*\)$/, "") ?? value.health;
  return (
    <div className="stack">
      <p className="muted small">
        On their turn a player picks attackers, each with its own target. The attacked player may then pick blockers, and the match deals the damage: first strike first, then everyone else. Attack abilities can&apos;t be used in a game with this system.
      </p>
      <fieldset>
        <legend>Damage</legend>
        <div className="row wrap">
          <Pick label="A card deals its" value={value.attack} options={fields} disabled={disabled} onChange={(attack) => set({ attack })} />
          <Pick label="When it blocks or hits back, its" value={value.defense ?? ""} empty="Same number" options={fields} disabled={disabled} onChange={(defense) => set({ defense })} />
          <Pick label="Damage lowers a card's" value={value.health} options={fields} disabled={disabled} onChange={(health) => set({ health })} />
          <Pick label="Damage to a player lowers" value={value.resource} options={resourceOptions(snap)} disabled={disabled} onChange={(resource) => set({ resource })} />
        </div>
        {!dies && (
          <p className="notice notice-warning small">
            Nothing destroys a card whose {healthName} runs out yet.{" "}
            <button type="button" className="link" disabled={disabled || !rules.zones.some((z) => z.role === "discard")} onClick={() => onAddCheck(value.health)}>
              Destroy cards at 0 {healthName}
            </button>
          </p>
        )}
        <Check label="Damage past what destroys a card also hits its controller" checked={!!value.excess} disabled={disabled} onChange={(excess) => set({ excess })} />
        <Check label="An attacked card hits back" checked={value.fightBack} disabled={disabled} onChange={(fightBack) => set({ fightBack })} />
      </fieldset>
      <fieldset>
        <legend>Attacking</legend>
        <div className="row wrap">
          <Pick label="Attack in" value={value.phase ?? ""} empty="Any phase" options={phaseOptions({ ...snap, rules })} disabled={disabled} onChange={(phase) => set({ phase })} />
          <Check label="Attacking taps the card" checked={value.taps} disabled={disabled} onChange={(taps) => set({ taps })} />
          <Check label="Cards can attack on the turn they arrive" checked={!!value.atOnce} disabled={disabled} onChange={(atOnce) => set({ atOnce })} />
          <Check label="Only one attack a turn (with any number of cards)" checked={!!value.once} disabled={disabled} onChange={(once) => set({ once })} />
        </div>
        <div className="row wrap" role="group" aria-label="Which cards fight">
          <span className="small muted">Which cards fight (none ticked: all with that number):</span>
          {snap.cardTypes.map((t) => (
            <Check key={t.id} label={t.name} checked={!!value.cardTypes?.includes(t.id)} disabled={disabled} onChange={(on) => set({ cardTypes: on ? [...(value.cardTypes ?? []), t.id] : value.cardTypes?.filter((x) => x !== t.id) })} />
          ))}
        </div>
        {(board || reach.kind !== "anywhere") && (
          <div className="row wrap">
            <Pick
              label="An attack reaches"
              value={reach.kind}
              options={[
                { value: "anywhere", label: "Everything" },
                { value: "lane", label: board?.layout === "grid" ? "Its own column" : "Its own lane" },
                { value: "within", label: "A number of spaces" },
              ]}
              disabled={disabled}
              onChange={(k) => set({ reach: k === "within" ? { kind: "within", spaces: 1 } : { kind: k as "anywhere" | "lane" } })}
            />
            {reach.kind === "within" && <NumberInput label="Spaces" value={reach.spaces} min={1} max={16} disabled={disabled} onChange={(n) => set({ reach: { kind: "within", spaces: Math.max(1, Math.min(16, Math.round(n ?? 1))) } })} />}
            {!board && <span className="notice notice-warning small">This needs a board. Add one under Lanes and grid.</span>}
          </div>
        )}
      </fieldset>
      {blocking && (
        <fieldset>
          <legend>Blocking</legend>
          <div className="row wrap">
            <NumberInput label="Most blockers for one attacker" allowEmpty value={value.maxBlockers || null} min={1} max={20} disabled={disabled} onChange={(n) => set({ maxBlockers: n ? Math.max(1, Math.min(20, Math.round(n))) : undefined })} />
          </div>
          <p className="muted small">Empty means any number. When several cards block one attacker, the attacking player splits its damage among them; an automatic split is filled in.</p>
        </fieldset>
      )}
      <p className="muted small">First strike, Double strike, Haste and Vigilance are in the list of common keywords, under Keywords.</p>
    </div>
  );
}
