// Match-wide states (weather, day and night, a threat level) in abilities:
// the trigger, the condition, the step and the words for them.
import type { Comparison, Condition, MatchStateDef, SetupSnapshot, Step, StateChange, Trigger } from "../api/types";
import { COMPARISON_OPTIONS, Num, ParamInput, Pick, type Option, type ParamScope } from "./controls";

const states = (snap: SetupSnapshot): MatchStateDef[] => snap.rules.states ?? [];
export const hasStates = (snap: SetupSnapshot) => states(snap).length > 0;
export const stateOptions = (snap: SetupSnapshot): Option[] => states(snap).map((s) => ({ value: s.id, label: s.name || s.id }));
export const findState = (snap: SetupSnapshot, id: string) => states(snap).find((s) => s.id === id);
const valuesOf = (snap: SetupSnapshot, id: string) => findState(snap, id)?.values ?? [];
const isNumber = (snap: SetupSnapshot, id: string) => valuesOf(snap, id).length === 0;
const valueOptions = (snap: SetupSnapshot, id: string): Option[] => valuesOf(snap, id).map((v) => ({ value: v.id, label: v.name || v.id }));

const NO_STATES = "This game has no match states. Add them in Game setup, Rules, Match states.";

export const stateName = (snap: SetupSnapshot, id: string) => findState(snap, id)?.name || id || "a match state";
const valueName = (snap: SetupSnapshot, id: string, value: string) => valuesOf(snap, id).find((v) => v.id === value)?.name || value || "?";

/** "the Weather is Rain". */
export function stateConditionText(c: Extract<Condition, { type: "matchState" }>, snap: SetupSnapshot, compare: (c: Comparison, n: number) => string): string {
  return `the ${stateName(snap, c.state)} is ${c.value !== undefined ? valueName(snap, c.state, c.value) : compare(c.comparison ?? "atLeast", c.amount ?? 0)}`;
}

export function stateTriggerText(t: Extract<Trigger, { event: "stateChanged" }>, snap: SetupSnapshot): string {
  const name = stateName(snap, t.state);
  if (t.value !== undefined) return `When the ${name} becomes ${valueName(snap, t.state, t.value)}`;
  if (t.reaches !== undefined) return `When the ${name} reaches ${t.reaches}`;
  return `When the ${name} changes`;
}

export function stateStepText(s: Extract<Step, { do: "setState" }>, snap: SetupSnapshot, words: (v: unknown) => string): string {
  const name = `the ${stateName(snap, s.state)}`;
  const c = s.change;
  switch (c.kind) {
    case "value":
      return `change ${name} to ${valueName(snap, s.state, c.value)}`;
    case "next":
      return `move ${name} on to the next one`;
    case "random":
      return `change ${name} to a random one`;
    case "number":
      return `set ${name} to ${words(c.value)}`;
    case "add":
      return typeof c.amount === "number" && c.amount < 0 ? `lower ${name} by ${-c.amount}` : `raise ${name} by ${words(c.amount)}`;
  }
}

export const defaultStateTrigger = (snap: SetupSnapshot): Trigger => ({ event: "stateChanged", state: states(snap)[0]?.id ?? "" });
export function defaultStateCondition(snap: SetupSnapshot, id = states(snap)[0]?.id ?? ""): Condition {
  return isNumber(snap, id) ? { type: "matchState", state: id, comparison: "atLeast", amount: 1 } : { type: "matchState", state: id, value: valuesOf(snap, id)[0].id };
}
function defaultChange(snap: SetupSnapshot, id: string): StateChange {
  return isNumber(snap, id) ? { kind: "add", amount: 1 } : { kind: "value", value: valuesOf(snap, id)[0].id };
}
export const defaultStateStep = (snap: SetupSnapshot, id = states(snap)[0]?.id ?? ""): Step => ({ do: "setState", state: id, change: defaultChange(snap, id) });

export function StateTriggerFields({ value, onChange, snap, disabled }: { value: Extract<Trigger, { event: "stateChanged" }>; onChange: (t: Trigger) => void; snap: SetupSnapshot; disabled?: boolean }) {
  const number = isNumber(snap, value.state);
  return (
    <>
      <Pick label="State" value={value.state} options={stateOptions(snap)} disabled={disabled} onChange={(state) => onChange({ event: "stateChanged", state })} />
      {number ? (
        <>
          <Pick label="Change" value={value.reaches === undefined ? "" : "reaches"} empty="Any change" options={[{ value: "reaches", label: "Going up to a number, or past it" }]} disabled={disabled} onChange={(v) => onChange({ event: "stateChanged", state: value.state, reaches: v ? 5 : undefined })} />
          {value.reaches !== undefined && <Num label="Number" value={value.reaches} disabled={disabled} onChange={(n) => onChange({ ...value, reaches: Math.round(n) })} />}
        </>
      ) : (
        <Pick label="Becomes" value={value.value ?? ""} empty="Anything" options={valueOptions(snap, value.state)} disabled={disabled} onChange={(v) => onChange({ event: "stateChanged", state: value.state, value: v || undefined })} />
      )}
      {!hasStates(snap) && <span className="muted small">{NO_STATES}</span>}
    </>
  );
}

export function StateConditionFields({ value, onChange, snap, disabled }: { value: Extract<Condition, { type: "matchState" }>; onChange: (c: Condition) => void; snap: SetupSnapshot; disabled?: boolean }) {
  return (
    <div className="row wrap">
      <Pick label="State" value={value.state} options={stateOptions(snap)} disabled={disabled} onChange={(state) => onChange(defaultStateCondition(snap, state))} />
      {value.value !== undefined ? (
        <Pick label="Is" value={value.value} options={valueOptions(snap, value.state)} disabled={disabled} onChange={(v) => onChange({ type: "matchState", state: value.state, value: v })} />
      ) : (
        <>
          <Pick label="Compare" value={value.comparison ?? "atLeast"} options={COMPARISON_OPTIONS} disabled={disabled} onChange={(c) => onChange({ ...value, comparison: c as Comparison })} />
          <Num label="Than" value={value.amount ?? 0} disabled={disabled} onChange={(n) => onChange({ ...value, amount: Math.round(n) })} />
        </>
      )}
    </div>
  );
}

export function StateStep({ step, onChange, scope, disabled }: { step: Extract<Step, { do: "setState" }>; onChange: (s: Step) => void; scope: ParamScope; disabled?: boolean }) {
  const { snap } = scope;
  const number = isNumber(snap, step.state);
  const c = step.change;
  const set = (change: StateChange) => onChange({ ...step, change });
  const start: Record<StateChange["kind"], StateChange> = {
    value: { kind: "value", value: valuesOf(snap, step.state)[0]?.id ?? "" },
    next: { kind: "next" },
    random: { kind: "random" },
    number: { kind: "number", value: 1 },
    add: { kind: "add", amount: 1 },
  };
  const amount = (value: unknown, label: string, onValue: (v: unknown) => void) => (
    <ParamInput param={{ key: "amount", label, kind: "integer", required: true, default: 1, description: "" }} value={value} scope={scope} disabled={disabled} onChange={(v) => onValue(v ?? 0)} />
  );
  return (
    <>
      <div className="row wrap">
        <Pick label="State" value={step.state} options={stateOptions(snap)} disabled={disabled} onChange={(state) => onChange(defaultStateStep(snap, state))} />
        <Pick
          label="Change it"
          value={c.kind}
          options={
            number
              ? [
                  { value: "add", label: "Add to it, or take away" },
                  { value: "number", label: "To a number" },
                ]
              : [
                  { value: "value", label: "To one of its values" },
                  { value: "next", label: "To the next value" },
                  { value: "random", label: "To a random value" },
                ]
          }
          disabled={disabled}
          onChange={(k) => set(start[k as StateChange["kind"]])}
        />
        {c.kind === "value" && <Pick label="Value" value={c.value} options={valueOptions(snap, step.state)} disabled={disabled} onChange={(value) => set({ kind: "value", value })} />}
        {c.kind === "number" && amount(c.value, "Number", (value) => set({ kind: "number", value }))}
        {c.kind === "add" && amount(c.amount, "Add", (v) => set({ kind: "add", amount: v }))}
      </div>
      {!hasStates(snap) && <p className="muted small">{NO_STATES}</p>}
    </>
  );
}
