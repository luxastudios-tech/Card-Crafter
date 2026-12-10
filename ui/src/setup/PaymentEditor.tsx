// How element costs are paid: the game default (rules) and per card type.
// Mirrors ElementPayment in crates/cardforge-core/src/setup/ability.rs.
import type { ElementPayment, SetupSnapshot } from "../api/types";
import { EffectPicker, effectProblem, numberFieldOptions, ParamForm, Pick, zoneOptions, type ParamScope } from "../effects/controls";
import { useEffectLibrary } from "../effects/library";
import { Check } from "./controls";

type Method = ElementPayment["method"];

export const PAYMENT_LABELS: Record<Method, string> = {
  pool: "Spend from element pools",
  sacrifice: "Move cards of that element (for example, discard them)",
  attached: "Use cards of that element attached to the card",
  countOnly: "Have enough cards of that element in a zone (nothing is spent)",
  custom: "Custom (described, or checked by a payment effect)",
};

function fresh(method: Method, snap: SetupSnapshot): ElementPayment {
  const zone = (role: string) => snap.rules.zones.find((z) => z.role === role)?.id ?? snap.rules.zones[0]?.id ?? "";
  switch (method) {
    case "pool":
      return { method };
    case "sacrifice":
      return { method, fromZone: zone("play"), toZone: zone("discard"), byField: null };
    case "attached":
      return { method, consume: false, toZone: null };
    case "countOnly":
      return { method, zone: zone("play") };
    case "custom":
      return { method, description: "", effectId: null };
  }
}

/**
 * `value` undefined means "use the game default" when `inherit` is given
 * (card types); the rules editor always has a value.
 */
export function PaymentEditor({
  value,
  onChange,
  snap,
  disabled,
  inherit,
}: {
  value: ElementPayment | undefined;
  onChange: (p: ElementPayment | undefined) => void;
  snap: SetupSnapshot;
  disabled?: boolean;
  inherit?: string;
}) {
  const lib = useEffectLibrary();
  const zones = zoneOptions(snap);
  const scope: ParamScope = { snap, cardRefs: [], cards: [] };
  const v = value ?? (inherit === undefined ? { method: "pool" as const } : undefined);
  return (
    <div className="stack tight">
      <label>
        How element costs are paid
        <select
          aria-label="How element costs are paid"
          value={v?.method ?? ""}
          disabled={disabled}
          onChange={(e) => onChange(e.target.value ? fresh(e.target.value as Method, snap) : undefined)}
        >
          {inherit !== undefined && <option value="">{inherit}</option>}
          {(Object.keys(PAYMENT_LABELS) as Method[]).map((m) => (
            <option key={m} value={m}>
              {PAYMENT_LABELS[m]}
            </option>
          ))}
        </select>
      </label>
      {v?.method === "pool" && (
        <>
          <p className="muted small">Each element&apos;s pool is set on the element (starting amount, maximum, when it empties). An element can also be paid with a resource instead.</p>
          <Check
            label="Tap cards for what the pool is missing (such as lands)"
            checked={v.autoTap ?? false}
            disabled={disabled}
            onChange={(on) => onChange(on ? { method: "pool", autoTap: true } : { method: "pool" })}
          />
          {v.autoTap && (
            <p className="muted small">
              When a card is played or an ability used and the pool is short, the player&apos;s untapped cards whose ability only taps them to add to their pool are tapped for the rest. Cards that make one element go first. Abilities with conditions, targets or other costs are never used automatically.
            </p>
          )}
        </>
      )}
      {v?.method === "sacrifice" && (
        <div className="row wrap">
          <Pick label="From zone" value={v.fromZone} options={zones} disabled={disabled} onChange={(fromZone) => onChange({ ...v, fromZone })} />
          <Pick label="To zone" value={v.toZone} options={zones} disabled={disabled} onChange={(toZone) => onChange({ ...v, toZone })} />
          <Pick
            label="Each card pays"
            value={v.byField ?? ""}
            options={numberFieldOptions(snap).map((o) => ({ ...o, label: `its ${o.label}` }))}
            empty="1 point"
            disabled={disabled}
            onChange={(f) => onChange({ ...v, byField: f || null })}
          />
        </div>
      )}
      {v?.method === "attached" && (
        <div className="row wrap">
          <Check label="Use them up" checked={v.consume ?? false} disabled={disabled} onChange={(consume) => onChange({ ...v, consume, toZone: consume ? v.toZone ?? null : null })} />
          {v.consume && <Pick label="Move them to" value={v.toZone ?? ""} options={zones} empty="Discard pile" disabled={disabled} onChange={(z) => onChange({ ...v, toZone: z || null })} />}
        </div>
      )}
      {v?.method === "countOnly" && <Pick label="Zone" value={v.zone} options={zones} disabled={disabled} onChange={(zone) => onChange({ ...v, zone })} />}
      {v?.method === "custom" && <CustomPayment value={v} onChange={onChange} lib={lib} scope={scope} disabled={disabled} />}
    </div>
  );
}

function CustomPayment({
  value,
  onChange,
  lib,
  scope,
  disabled,
}: {
  value: Extract<ElementPayment, { method: "custom" }>;
  onChange: (p: ElementPayment) => void;
  lib: ReturnType<typeof useEffectLibrary>;
  scope: ParamScope;
  disabled?: boolean;
}) {
  const payments = lib.effects.filter((e) => e.kind === "payment");
  const effect = payments.find((e) => e.id === value.effectId);
  const problem = effectProblem(value.effectId, lib.effects, "payment", lib.loading);
  return (
    <>
      <label>
        Description
        <input
          value={value.description}
          maxLength={200}
          disabled={disabled}
          onChange={(e) => onChange({ ...value, description: e.target.value })}
          placeholder="e.g. Exile cards of that element from your discard pile"
        />
      </label>
      <EffectPicker
        label="Checked and paid by"
        value={value.effectId ?? ""}
        empty="Nothing (only described)"
        effects={payments}
        disabled={disabled}
        onChange={(id) => onChange({ ...value, effectId: id || null, params: undefined })}
      />
      {effect && (
        <ParamForm effect={effect} params={value.params ?? {}} scope={scope} disabled={disabled} onChange={(params) => onChange({ ...value, params: Object.keys(params).length ? params : undefined })} />
      )}
      {problem && <p className="notice notice-warning small">{problem}</p>}
      {!value.effectId && <p className="muted small">Without an effect, element costs are shown but not checked; the match log says so.</p>}
      {!lib.loading && payments.length === 0 && !value.effectId && (
        <p className="muted small">No payment effects are installed. Lua effects with &quot;kind&quot;: &quot;payment&quot; appear here after Reload on the Effects screen.</p>
      )}
    </>
  );
}
