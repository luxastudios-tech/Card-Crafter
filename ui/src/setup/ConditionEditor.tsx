// Visual builder for summoning requirement conditions.
import type { Comparison, Condition, Owner, SetupSnapshot } from "../api/types";
import { NumberInput } from "./controls";

/** Condition types this editor can build. Other types (made for abilities,
 * or such as "place on a card" for evolution) are kept as they are and get
 * an editor with the visual effect editor. */
type EditableType = "all" | "any" | "not" | "resourceCost" | "resourceAtLeast" | "cardCount" | "custom";

const TYPE_LABELS: Record<EditableType, string> = {
  all: "All of these",
  any: "Any of these",
  not: "Not",
  resourceCost: "Pay a resource",
  resourceAtLeast: "Have at least an amount of a resource",
  cardCount: "Count cards in a zone",
  custom: "Custom (described in words)",
};

export function defaultCondition(type: EditableType, snap: SetupSnapshot): Condition {
  const resourceId = snap.resources[0]?.id ?? "";
  const zone = snap.rules.zones.find((z) => z.role === "play")?.id ?? snap.rules.zones[0]?.id ?? "";
  switch (type) {
    case "all":
    case "any":
      return { type, conditions: [] };
    case "not":
      return { type, condition: { type: "resourceCost", resourceId, amount: null } };
    case "resourceCost":
      return { type, resourceId, amount: null };
    case "resourceAtLeast":
      return { type, resourceId, amount: 1 };
    case "cardCount":
      return { type, zone, owner: "self", cardTypeId: null, elementId: null, comparison: "atLeast", count: 1 };
    case "custom":
      return { type, description: "", effectId: null };
  }
}

export function ConditionEditor({
  value,
  onChange,
  onRemove,
  snap,
  disabled,
  depth = 0,
}: {
  value: Condition;
  onChange: (c: Condition) => void;
  onRemove?: () => void;
  snap: SetupSnapshot;
  disabled?: boolean;
  depth?: number;
}) {
  const resourceSelect = (id: string, set: (id: string) => void) => (
    <label>
      Resource
      <select value={id} onChange={(e) => set(e.target.value)} disabled={disabled}>
        {!snap.resources.some((r) => r.id === id) && <option value={id}>Choose…</option>}
        {snap.resources.map((r) => (
          <option key={r.id} value={r.id}>
            {r.name}
          </option>
        ))}
      </select>
    </label>
  );

  let body = null;
  switch (value.type) {
    case "all":
    case "any":
      body = (
        <div className="stack condition-children">
          {value.conditions.length === 0 && <p className="muted small">Add at least one condition.</p>}
          {value.conditions.map((c, i) => (
            <ConditionEditor
              key={i}
              value={c}
              snap={snap}
              disabled={disabled}
              depth={depth + 1}
              onChange={(n) => onChange({ ...value, conditions: value.conditions.map((x, j) => (j === i ? n : x)) })}
              onRemove={() => onChange({ ...value, conditions: value.conditions.filter((_, j) => j !== i) })}
            />
          ))}
          {depth < 6 && (
            <div>
              <button type="button" disabled={disabled} onClick={() => onChange({ ...value, conditions: [...value.conditions, defaultCondition("resourceCost", snap)] })}>
                Add condition
              </button>
            </div>
          )}
        </div>
      );
      break;
    case "not":
      body = (
        <div className="condition-children">
          <ConditionEditor value={value.condition} snap={snap} disabled={disabled} depth={depth + 1} onChange={(n) => onChange({ ...value, condition: n })} />
        </div>
      );
      break;
    case "resourceCost":
      body = (
        <div className="row wrap">
          {resourceSelect(value.resourceId, (resourceId) => onChange({ ...value, resourceId }))}
          <label>
            Amount
            <select
              value={value.amount === null ? "card" : "fixed"}
              onChange={(e) => onChange({ ...value, amount: e.target.value === "card" ? null : 1 })}
              disabled={disabled}
            >
              <option value="card">The card&apos;s own cost</option>
              <option value="fixed">A fixed amount</option>
            </select>
          </label>
          {value.amount !== null && <NumberInput label="Fixed amount" value={value.amount} min={0} disabled={disabled} onChange={(n) => onChange({ ...value, amount: n ?? 0 })} />}
        </div>
      );
      break;
    case "resourceAtLeast":
      body = (
        <div className="row wrap">
          {resourceSelect(value.resourceId, (resourceId) => onChange({ ...value, resourceId }))}
          <NumberInput label="At least" value={value.amount} disabled={disabled} onChange={(n) => onChange({ ...value, amount: n ?? 0 })} />
        </div>
      );
      break;
    case "cardCount":
      body = (
        <div className="row wrap">
          <label>
            Whose
            <select value={value.owner} onChange={(e) => onChange({ ...value, owner: e.target.value as Owner })} disabled={disabled}>
              <option value="self">Your</option>
              <option value="opponent">Opponent&apos;s</option>
              <option value="any">Anyone&apos;s</option>
            </select>
          </label>
          <label>
            Zone
            <select value={value.zone} onChange={(e) => onChange({ ...value, zone: e.target.value })} disabled={disabled}>
              {!snap.rules.zones.some((z) => z.id === value.zone) && <option value={value.zone}>{value.zone ? `${value.zone} (missing)` : "Choose…"}</option>}
              {snap.rules.zones.map((z) => (
                <option key={z.id} value={z.id}>
                  {z.name}
                </option>
              ))}
            </select>
          </label>
          <label>
            Card type
            <select value={value.cardTypeId ?? ""} onChange={(e) => onChange({ ...value, cardTypeId: e.target.value || null })} disabled={disabled}>
              <option value="">Any type</option>
              {snap.cardTypes.map((t) => (
                <option key={t.id} value={t.id}>
                  {t.name}
                </option>
              ))}
            </select>
          </label>
          <label>
            Element
            <select value={value.elementId ?? ""} onChange={(e) => onChange({ ...value, elementId: e.target.value || null })} disabled={disabled}>
              <option value="">Any element</option>
              {snap.elements.map((t) => (
                <option key={t.id} value={t.id}>
                  {t.name}
                </option>
              ))}
            </select>
          </label>
          <label>
            Compare
            <select value={value.comparison} onChange={(e) => onChange({ ...value, comparison: e.target.value as Comparison })} disabled={disabled}>
              <option value="atLeast">At least</option>
              <option value="atMost">At most</option>
              <option value="exactly">Exactly</option>
            </select>
          </label>
          <NumberInput label="Cards" value={value.count} min={0} disabled={disabled} onChange={(n) => onChange({ ...value, count: Math.max(0, n ?? 0) })} />
        </div>
      );
      break;
    case "custom":
      body = (
        <>
          <label>
            Description
            <input value={value.description} maxLength={200} disabled={disabled} onChange={(e) => onChange({ ...value, description: e.target.value })} placeholder="e.g. Discard a card from your hand" />
          </label>
          <p className="muted small">Custom conditions are saved and shown. Matches do not check them yet (the match log says so); custom effects arrive in a later update.</p>
        </>
      );
      break;
    default:
      body = <p className="muted small">This condition ({value.type}) is kept as it is. It can be changed once the visual effect editor arrives.</p>;
  }
  const editable = value.type in TYPE_LABELS;

  return (
    <div className="condition" data-depth={depth}>
      <div className="row wrap">
        <label>
          Condition
          <select value={value.type} disabled={disabled} onChange={(e) => onChange(defaultCondition(e.target.value as EditableType, snap))}>
            {!editable && <option value={value.type}>Other (kept as is)</option>}
            {(Object.keys(TYPE_LABELS) as EditableType[]).map((t) => (
              <option key={t} value={t}>
                {TYPE_LABELS[t]}
              </option>
            ))}
          </select>
        </label>
        {onRemove && (
          <button type="button" className="link danger-text" onClick={onRemove} disabled={disabled}>
            Remove
          </button>
        )}
      </div>
      {body}
    </div>
  );
}
