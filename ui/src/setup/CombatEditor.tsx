// Rules settings for resources in matches (on, off or the demo's settings)
// and for combat (which attacks are allowed, and blocking).
import type { Ability, CombatRules, GameRules, ResourceData, ResourceMode, SetupSnapshot } from "../api/types";
import { CombatSystemEditor, newCombatSystem } from "./CombatSystemEditor";
import { Check } from "./controls";

export const DEFAULT_COMBAT: CombatRules = { attackCards: true, attackPlayers: true, blocking: true };

/** A resource's settings in a few words: "starts at 0, +2 each turn, up to 10". */
export function resourceWords(d: ResourceData): string {
  const parts = [`starts at ${d.startingValue}`];
  if (d.generation.perTurn) parts.push(`${d.generation.perTurn > 0 ? "+" : ""}${d.generation.perTurn} each turn`);
  if (d.maxValue !== null && d.maxValue !== undefined) parts.push(`up to ${d.maxValue}`);
  return parts.join(", ");
}

/** The demo resource matching a project resource (same id, else same name). */
export function demoResourceFor(snap: SetupSnapshot, id: string, name: string) {
  const list = snap.demoResources ?? [];
  return list.find((r) => r.id === id) ?? list.find((r) => r.name.toLowerCase() === name.toLowerCase());
}

/** How each resource takes part in matches. Missing entries are "on". */
export function ResourceModesEditor({ rules, snap, disabled, onChange }: { rules: GameRules; snap: SetupSnapshot; disabled?: boolean; onChange: (modes: Record<string, ResourceMode> | undefined) => void }) {
  const modes = rules.resourceModes ?? {};
  const setMode = (id: string, mode: ResourceMode) => {
    const next = { ...modes };
    if (mode === "on") delete next[id];
    else next[id] = mode;
    onChange(Object.keys(next).length ? next : undefined);
  };
  if (snap.resources.length === 0) return <p className="muted small">This game has no resources yet. Add them under Resources.</p>;
  return (
    <div className="stack">
      <p className="muted small">
        Turn a resource (such as Energy) off when your game doesn't use it: players don't have it, it is not shown during matches, costs in it are free and effects that change it do nothing. Turn it back on any time; its settings are kept.
      </p>
      {snap.resources.map((r) => {
        const demo = demoResourceFor(snap, r.id, r.name);
        const mode = modes[r.id] ?? "on";
        return (
          <div className="row wrap" key={r.id}>
            <label>
              {r.name}
              <select aria-label={`${r.name} in matches`} value={mode} disabled={disabled} onChange={(e) => setMode(r.id, e.target.value as ResourceMode)}>
                <option value="on">On: its own settings ({resourceWords(r.data)})</option>
                {(demo || mode === "demo") && <option value="demo">Demo {r.name.toLowerCase()}{demo ? `: ${resourceWords(demo.data)}` : ""}</option>}
                <option value="off">Off: not used and not shown in matches</option>
              </select>
            </label>
          </div>
        );
      })}
    </div>
  );
}

/** Every ability set up in card types and keywords (card abilities live on the cards). */
function setupAbilities(snap: SetupSnapshot): Ability[] {
  return [...snap.cardTypes.flatMap((t) => t.data.abilities ?? []), ...snap.keywords.flatMap((k) => k.data.behavior ?? [])];
}

export function CombatEditor({ rules, snap, disabled, onChange, onAddCheck }: { rules: GameRules; snap: SetupSnapshot; disabled?: boolean; onChange: (combat: CombatRules | undefined) => void; /** Destroy cards whose number runs out. */ onAddCheck: (field: string) => void }) {
  const c = rules.combat ?? DEFAULT_COMBAT;
  const set = (patch: Partial<CombatRules>) => {
    const next = { ...c, ...patch };
    if (!next.untargetableStopsAttacks) delete next.untargetableStopsAttacks;
    if (!next.system) delete next.system;
    onChange(!next.system && next.attackCards && next.attackPlayers && next.blocking && !next.untargetableStopsAttacks ? undefined : next);
  };
  const abilities = setupAbilities(snap);
  const attacks = abilities.filter((a) => a.combat).length;
  const blocks = abilities.filter((a) => (a.targets ?? []).some((t) => t.block)).length;
  return (
    <div className="stack">
      <label>
        How cards fight
        <select aria-label="How cards fight" value={c.system ? "system" : "abilities"} disabled={disabled} onChange={(e) => set({ system: e.target.value === "system" ? newCombatSystem(rules, snap) : undefined })}>
          <option value="abilities">With attack abilities</option>
          <option value="system">With the combat system: pick attackers, then blockers</option>
        </select>
      </label>
      {c.system ? (
        <CombatSystemEditor value={c.system} rules={rules} snap={snap} blocking={c.blocking} disabled={disabled} onChange={(system) => set({ system })} onAddCheck={onAddCheck} />
      ) : (
      <p className="muted small">
        Attacks are abilities (for example a card type's innate "Attack" abilities). Mark an ability as an attack with its Combat setting, and a target as a blocker, in the ability editor; these rules then decide which may be used.
      </p>
      )}
      <div className="row wrap">
        <label>
          Creatures can attack
          <select
            aria-label="What can be attacked"
            value={c.attackCards && c.attackPlayers ? "both" : c.attackPlayers ? "players" : c.attackCards ? "cards" : "none"}
            disabled={disabled}
            onChange={(e) => {
              const v = e.target.value;
              set({ attackCards: v === "both" || v === "cards", attackPlayers: v === "both" || v === "players" });
            }}
          >
            <option value="both">Opposing creatures and the opposing player</option>
            <option value="players">Only the opposing player</option>
            <option value="cards">Only opposing creatures</option>
            <option value="none">Nothing (no attacks)</option>
          </select>
        </label>
        <Check label="Defenders may block attacks with their creatures" checked={c.blocking} disabled={disabled} onChange={(blocking) => set({ blocking })} />
        <Check
          label={'"Can\'t be targeted" also stops being attacked and blocking'}
          checked={!!c.untargetableStopsAttacks}
          disabled={disabled}
          onChange={(v) => set({ untargetableStopsAttacks: v })}
        />
      </div>
      <p className="muted small">Off (the usual Hexproof): a card that can't be targeted can still be attacked and can still block, because attacking and blocking are not targeting.</p>
      {!c.system && <p className="muted small">
        {attacks === 0 && blocks === 0
          ? "No card type or keyword ability is marked as an attack or has a blocker yet, so these settings change nothing until one is (abilities on single cards count too)."
          : `Card types and keywords have ${attacks} attack${attacks === 1 ? "" : "s"} and ${blocks} with a blocker. Abilities on single cards follow these rules too.`}
      </p>}
    </div>
  );
}
