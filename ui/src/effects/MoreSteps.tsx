// Editors for dice, random tables, "repeat", "later" and "remember" steps.
import type { ReactNode } from "react";
import type { LaterMoment, LibraryParam, RememberWhat, Step } from "../api/types";
import { ConditionEditor, defaultCondition } from "../setup/ConditionEditor";
import { cardTypeOptions, elementOptions, Num, ownerOptions, ParamInput, phaseOptions, Pick, type Option, type ParamScope } from "./controls";
import { toKey } from "./stepKinds";

type Of<K extends Step["do"]> = Extract<Step, { do: K }>;

interface Common {
  scope: ParamScope;
  disabled?: boolean;
  /** Renders an editor for a list of steps inside this one. */
  inner: (steps: Step[], onChange: (s: Step[]) => void, asksEarly?: boolean) => ReactNode;
}

const numberParam = (key: string, label: string, def: number, min?: number, max?: number): LibraryParam => ({ key, label, kind: "integer", required: true, default: def, min, max, description: "" });

function NameInput({ label, value, onChange, disabled, title }: { label: string; value: string; onChange: (v: string) => void; disabled?: boolean; title?: string }) {
  return (
    <label title={title}>
      {label}
      <input className="narrow mono" value={value} maxLength={40} disabled={disabled} onChange={(e) => onChange(toKey(e.target.value))} />
    </label>
  );
}

const RESULT_HELP = "Later steps can use the number under this name (From: a result), and \"If\" can check it";

export function DiceStep({ step, onChange, scope, disabled }: Common & { step: Of<"rollDice">; onChange: (s: Step) => void }) {
  return (
    <>
      <div className="row wrap">
        <ParamInput param={numberParam("count", "How many dice", 1, 1, 50)} value={step.count ?? 1} scope={scope} disabled={disabled} onChange={(v) => onChange({ ...step, count: v ?? 1 })} />
        <ParamInput param={numberParam("sides", "Sides", 6, 2, 1000)} value={step.sides ?? 6} scope={scope} disabled={disabled} onChange={(v) => onChange({ ...step, sides: v ?? 6 })} />
        <ParamInput param={{ ...numberParam("plus", "Add", 0), required: false }} value={step.plus} scope={scope} disabled={disabled} onChange={(v) => onChange({ ...step, plus: v === 0 ? undefined : v })} />
        <Pick
          label="What counts"
          value={step.keep ?? "all"}
          options={[
            { value: "all", label: "All dice together" },
            { value: "highest", label: "Only the highest" },
            { value: "lowest", label: "Only the lowest" },
          ]}
          disabled={disabled}
          onChange={(k) => onChange({ ...step, keep: k === "all" ? undefined : (k as "highest" | "lowest") })}
        />
        <NameInput label="Result name" value={step.key} disabled={disabled} title={RESULT_HELP} onChange={(key) => onChange({ ...step, key })} />
      </div>
      <p className="muted small">Later steps can use the result as a number (From: A result), and an &quot;If&quot; step can check it.</p>
    </>
  );
}

export function TableStep({ step, onChange, disabled, inner }: Common & { step: Of<"randomTable">; onChange: (s: Step) => void }) {
  const total = step.rows.reduce((n, r) => n + (r.weight ?? 1), 0) || 1;
  const setRow = (i: number, patch: Partial<Of<"randomTable">["rows"][number]>) => onChange({ ...step, rows: step.rows.map((r, j) => (j === i ? { ...r, ...patch } : r)) });
  return (
    <>
      <p className="muted small">One row is drawn. A row with chance 3 comes up three times as often as one with chance 1.</p>
      {step.rows.map((r, i) => (
        <div key={i} className="step-branch">
          <div className="row wrap">
            <label>
              Row {i + 1}
              <input value={r.label} maxLength={60} disabled={disabled} aria-label={`Row ${i + 1} name`} onChange={(e) => setRow(i, { label: e.target.value })} />
            </label>
            <Num label="Chance" value={r.weight ?? 1} min={1} max={1000} disabled={disabled} onChange={(n) => setRow(i, { weight: Math.max(1, Math.min(1000, Math.round(n))) })} />
            <span className="muted small">{Math.round(((r.weight ?? 1) / total) * 1000) / 10}%</span>
            <button type="button" className="icon minus" aria-label={`Remove row ${i + 1}`} title={`Remove row ${i + 1}`} disabled={disabled || step.rows.length <= 1} onClick={() => onChange({ ...step, rows: step.rows.filter((_, j) => j !== i) })}>
              −
            </button>
          </div>
          {inner(r.steps, (steps) => setRow(i, { steps }))}
        </div>
      ))}
      <div className="row wrap">
        <button type="button" disabled={disabled || step.rows.length >= 20} onClick={() => onChange({ ...step, rows: [...step.rows, { label: `Row ${step.rows.length + 1}`, weight: 1, steps: [] }] })}>
          Add row
        </button>
        <NameInput label="Result name (optional)" value={step.key ?? ""} disabled={disabled} title="Later steps can use the number of the row drawn (1 for the first)" onChange={(key) => onChange({ ...step, key: key || undefined })} />
      </div>
    </>
  );
}

export function RepeatStep({ step, onChange, scope, disabled, inner, subjects }: Common & { step: Of<"repeat">; onChange: (s: Step) => void; subjects: Option[] }) {
  const mode = step.until ? "until" : step.ask ? "ask" : "times";
  return (
    <>
      <div className="row wrap">
        <Pick
          label="How often"
          value={mode}
          options={[
            { value: "times", label: "A number of times" },
            { value: "until", label: "Until something is true" },
            { value: "ask", label: "As long as you want to" },
          ]}
          disabled={disabled}
          onChange={(m) => {
            const base = { do: "repeat" as const, key: step.key, steps: step.steps };
            onChange(m === "times" ? { ...base, times: 2 } : m === "until" ? { ...base, until: defaultCondition("cardCount", scope.snap), max: step.max } : { ...base, ask: true, max: step.max });
          }}
        />
        {mode === "times" ? (
          <ParamInput param={numberParam("times", "Times", 2, 1, 100)} value={step.times ?? 2} scope={scope} disabled={disabled} onChange={(v) => onChange({ ...step, times: v ?? 1 })} />
        ) : (
          <Num label="At most" value={step.max ?? 20} min={1} max={100} disabled={disabled} onChange={(n) => onChange({ ...step, max: Math.max(1, Math.min(100, Math.round(n))) })} />
        )}
        <NameInput label="Result name (optional)" value={step.key ?? ""} disabled={disabled} title="The steps inside can use the number of the current time: 1, then 2, then 3" onChange={(key) => onChange({ ...step, key: key || undefined })} />
      </div>
      {step.until && (
        <>
          <p className="muted small">It stops as soon as this is true. Checked after each time.</p>
          <ConditionEditor value={step.until} snap={scope.snap} mode="ability" subjects={subjects} disabled={disabled} onChange={(until) => onChange({ ...step, until })} />
          <label className="check">
            <input type="checkbox" checked={!!step.checkFirst} disabled={disabled} onChange={(e) => onChange({ ...step, checkFirst: e.target.checked || undefined })} />
            Also check it before the first time
          </label>
        </>
      )}
      <div className="step-branch">
        <strong className="small">Each time</strong>
        {inner(step.steps, (steps) => onChange({ ...step, steps }))}
      </div>
    </>
  );
}

export function LaterStep({ step, onChange, scope, disabled, inner }: Common & { step: Of<"later">; onChange: (s: Step) => void }) {
  const w = step.when;
  const set = (p: Partial<LaterMoment>) => {
    const when = { ...w, ...p };
    for (const k of ["skip", "times", "phase"] as const) if (!when[k] || (k === "times" && when[k] === 1)) delete when[k];
    onChange({ ...step, when });
  };
  return (
    <>
      <div className="row wrap">
        <Pick
          label="When"
          value={w.event}
          options={[
            { value: "turnStarts", label: "At the start of a turn" },
            { value: "turnEnds", label: "At the end of a turn" },
            { value: "phaseStarts", label: "At the start of a phase" },
          ]}
          disabled={disabled}
          onChange={(e) => set({ event: e as LaterMoment["event"], phase: e === "phaseStarts" ? (scope.snap.rules.phases[0]?.id ?? "") : undefined })}
        />
        {w.event === "phaseStarts" && <Pick label="Phase" value={w.phase ?? ""} options={phaseOptions(scope.snap)} disabled={disabled} onChange={(phase) => set({ phase })} />}
        <Pick label="Whose turn" value={w.whose ?? "any"} options={ownerOptions(scope.snap, w.whose)} disabled={disabled} onChange={(o) => set({ whose: o as LaterMoment["whose"] })} />
        <Pick label="Which one" value={String(w.skip ?? 0)} options={["The next one", "The one after that", "The third one", "The fourth one", "The fifth one"].map((label, i) => ({ value: String(i), label }))} disabled={disabled} onChange={(n) => set({ skip: Number(n) })} />
        <Num label="How many times" value={w.times ?? 1} min={1} max={20} disabled={disabled} onChange={(n) => set({ times: Math.max(1, Math.min(20, Math.round(n))) })} />
      </div>
      <p className="muted small">These steps wait, then resolve as an ability of their own. They still know the cards and players chosen now.</p>
      <div className="step-branch">
        <strong className="small">Then do</strong>
        {inner(step.steps, (steps) => onChange({ ...step, steps }), true)}
      </div>
    </>
  );
}

const WHO_PICKS: Option[] = [
  { value: "controller", label: "You choose" },
  { value: "opponent", label: "Your opponent chooses" },
  { value: "random", label: "Chosen at random" },
];

export function RememberStep({ step, onChange, scope, disabled, refs }: Common & { step: Of<"remember">; onChange: (s: Step) => void; refs: Option[] }) {
  const what = step.what;
  const set = (w: RememberWhat) => onChange({ ...step, what: w });
  const start: Record<RememberWhat["kind"], RememberWhat> = {
    targets: { kind: "targets", of: refs.find((r) => !["this", "trigger", "each"].includes(r.value))?.value ?? "this" },
    element: { kind: "element" },
    cardType: { kind: "cardType" },
    number: { kind: "number", min: 1, max: 6 },
    value: { kind: "value", value: 1 },
    nothing: { kind: "nothing" },
  };
  const options = what.kind === "element" ? elementOptions(scope.snap) : what.kind === "cardType" ? cardTypeOptions(scope.snap) : [];
  return (
    <>
      <div className="row wrap">
        <Pick
          label="Remember"
          value={what.kind}
          options={[
            { value: "targets", label: "A card or player" },
            { value: "element", label: "An element someone chooses" },
            { value: "cardType", label: "A card type someone chooses" },
            { value: "number", label: "A number someone chooses" },
            { value: "value", label: "A number worked out now" },
            { value: "nothing", label: "Nothing (forget it)" },
          ]}
          disabled={disabled}
          onChange={(k) => set(start[k as RememberWhat["kind"]])}
        />
        <NameInput label="Remember it as" value={step.key} disabled={disabled} onChange={(key) => onChange({ ...step, key })} />
        {what.kind === "targets" && <Pick label="Which" value={what.of} options={refs} disabled={disabled} onChange={(of) => set({ ...what, of })} />}
        {what.kind === "value" && <ParamInput param={numberParam("value", "Number", 1)} value={what.value} scope={scope} disabled={disabled} onChange={(v) => set({ ...what, value: v ?? 0 })} />}
        {what.kind === "number" && (
          <>
            <Num label="From" value={what.min} disabled={disabled} onChange={(n) => set({ ...what, min: Math.round(n), max: Math.max(Math.round(n), what.max) })} />
            <Num label="To" value={what.max} disabled={disabled} onChange={(n) => set({ ...what, max: Math.round(n), min: Math.min(Math.round(n), what.min) })} />
          </>
        )}
        {(what.kind === "element" || what.kind === "cardType" || what.kind === "number") && (
          <Pick label="Who picks" value={what.chooser ?? "controller"} options={WHO_PICKS} disabled={disabled} onChange={(c) => set({ ...what, chooser: c === "controller" ? undefined : (c as "opponent" | "random") })} />
        )}
      </div>
      {(what.kind === "element" || what.kind === "cardType") && (
        <span className="row wrap" role="group" aria-label="Offered">
          {options.map((o) => (
            <label key={o.value} className="check">
              <input
                type="checkbox"
                checked={(what.options ?? []).includes(o.value)}
                disabled={disabled}
                onChange={(e) => {
                  const next = e.target.checked ? [...(what.options ?? []), o.value] : (what.options ?? []).filter((x) => x !== o.value);
                  set({ ...what, options: next.length ? options.map((x) => x.value).filter((v) => next.includes(v)) : undefined });
                }}
              />
              {o.label}
            </label>
          ))}
          {!what.options?.length && <span className="muted small">None ticked: all of them are offered.</span>}
        </span>
      )}
      <p className="muted small">This card&apos;s other abilities can use it, in values, targets and conditions. It is forgotten when the card comes into play again.</p>
    </>
  );
}
