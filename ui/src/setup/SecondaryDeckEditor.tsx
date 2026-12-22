import type { GameRules, SecondaryDeckRule, SetupSnapshot } from "../api/types";
import { Check, NumberInput } from "./controls";
import { DeckRuleList } from "./RulesEditor";

/** Zones a secondary deck can start in: the player's own, and not the deck, the hand or a play zone. */
export function secondaryZones(rules: GameRules) {
  return rules.zones.filter((z) => !z.shared && z.role !== "deck" && z.role !== "hand" && z.role !== "play");
}

/** Drop empty optional settings. */
function tidy(r: SecondaryDeckRule): SecondaryDeckRule {
  const out = { ...r };
  if (!out.cardTypeIds?.length) {
    delete out.cardTypeIds;
    delete out.onlyThere;
  }
  if (!out.onlyThere) delete out.onlyThere;
  if (!out.playable) delete out.playable;
  if (out.maxCopies === null || out.maxCopies === undefined) delete out.maxCopies;
  if (!out.custom?.length) delete out.custom;
  if (!out.returnToIt) {
    delete out.returnToIt;
    delete out.returnPlace;
  }
  if (out.returnPlace !== "bottom") delete out.returnPlace;
  return out;
}

/** Game rules › Deck building: a second deck each player may bring, with its own rules and names. */
export function SecondaryDeckEditor({ rules, snap, disabled, onChange }: { rules: GameRules; snap: SetupSnapshot; disabled?: boolean; onChange: (r: SecondaryDeckRule | undefined) => void }) {
  const r = rules.deck.secondary;
  const zones = secondaryZones(rules);
  const label = r?.label.trim() || "Secondary";
  const set = (patch: Partial<SecondaryDeckRule>) => r && onChange(tidy({ ...r, ...patch }));
  const types = r?.cardTypeIds ?? [];
  return (
    <div className="stack" data-testid="secondary-deck-rule">
      <Check
        label="Players can bring a second deck with its own rules (like an extra deck)"
        checked={!!r}
        disabled={disabled}
        onChange={(on) => onChange(on ? { primaryLabel: "Primary", label: "Secondary", zone: zones[0]?.id ?? "", shuffle: false, required: false, minSize: 0, maxSize: 15 } : undefined)}
      />
      {r && (
        <>
          <p className="muted small">Each deck in the Deck Builder is tagged with one of these names, and players pick one of each kind before a match.</p>
          <div className="row wrap">
            <label>
              Name for the main deck
              <input value={r.primaryLabel} maxLength={40} disabled={disabled} placeholder="Primary" onChange={(e) => onChange({ ...r, primaryLabel: e.target.value })} />
            </label>
            <label>
              Name for the second deck
              <input value={r.label} maxLength={40} disabled={disabled} placeholder="Secondary" onChange={(e) => onChange({ ...r, label: e.target.value })} />
            </label>
            <label>
              The {label} deck starts the match in
              <select value={r.zone} disabled={disabled} onChange={(e) => set({ zone: e.target.value })}>
                {!zones.some((z) => z.id === r.zone) && <option value={r.zone}>Choose a zone…</option>}
                {zones.map((z) => (
                  <option key={z.id} value={z.id}>
                    {z.name}
                  </option>
                ))}
              </select>
            </label>
          </div>
          {zones.length === 0 && <p className="small danger-text">Add a zone for it under Zones first (one per player, for example “{label} deck”, seen only by its owner).</p>}
          <div className="row wrap">
            <Check label="Shuffle it at the start" checked={r.shuffle} disabled={disabled} onChange={(v) => set({ shuffle: v })} />
            <Check label="Every player must bring one" checked={r.required} disabled={disabled} onChange={(v) => set({ required: v })} />
            <Check label="Cards can be played straight from it" checked={!!r.playable} disabled={disabled} onChange={(v) => set({ playable: v })} />
          </div>
          <div className="row wrap">
            <Check label={`Cards from it return to it instead of the discard pile`} checked={!!r.returnToIt} disabled={disabled} onChange={(v) => set({ returnToIt: v })} />
            {r.returnToIt && (
              <label>
                They go back
                <select aria-label={`How cards return to the ${label} deck`} value={r.returnPlace ?? "shuffle"} disabled={disabled} onChange={(e) => set({ returnPlace: e.target.value as "shuffle" | "bottom" })}>
                  <option value="shuffle">Shuffled in</option>
                  <option value="bottom">On the bottom</option>
                </select>
              </label>
            )}
          </div>
          <p className="muted small indent">
            {r.playable ? `Its cards can be played like cards in the hand, paying their costs.` : `Its cards only leave it through effects (for example "Play a card from your ${label} deck", or a summon that uses materials).`}
          </p>
          <div className="row wrap">
            <NumberInput label="Fewest cards" value={r.minSize} min={0} disabled={disabled} onChange={(v) => set({ minSize: v ?? 0 })} />
            <NumberInput label="Most cards" value={r.maxSize} allowEmpty min={0} disabled={disabled} onChange={(v) => set({ maxSize: v })} />
            <NumberInput label="Copies of a card (empty: as in the main deck)" value={r.maxCopies ?? null} allowEmpty min={1} disabled={disabled} onChange={(v) => set({ maxCopies: v })} />
          </div>
          {snap.cardTypes.length > 0 && (
            <>
              <p className="small">Card types allowed in it (none ticked = any)</p>
              <div className="row wrap" aria-label={`${label} deck card types`}>
                {snap.cardTypes.map((t) => (
                  <Check
                    key={t.id}
                    label={t.name}
                    checked={types.includes(t.id)}
                    disabled={disabled}
                    onChange={(on) => set({ cardTypeIds: on ? [...types.filter((x) => x !== t.id), t.id] : types.filter((x) => x !== t.id) })}
                  />
                ))}
              </div>
              {types.length > 0 && (
                <Check label={`Those card types can only go in the ${label} deck`} checked={!!r.onlyThere} disabled={disabled} onChange={(v) => set({ onlyThere: v })} />
              )}
            </>
          )}
          <p className="small">Deck rules for {label} decks only</p>
          <DeckRuleList rules={r.custom ?? []} snap={snap} disabled={disabled} onChange={(custom) => set({ custom })} />
        </>
      )}
    </div>
  );
}
